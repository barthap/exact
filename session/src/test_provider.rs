//! `exact test` answers local module operations from a process of the app's own when
//! `EXACT_TEST_MODULES` names its Unix socket. One line of JSON per message. The process may
//! ask for a request; the test's `answer fetch` and `fail fetch` steps answer it.
use crate::test_faults::{Faults, Table};
use exact_engine_api::{CapabilityInfo, Kind, Reply, Work};
use exact_js_value::Shape;
use exact_plan::{ModulesRow, Plan, Value};
use serde_json::{json, Value as Json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) struct Provider(BufReader<UnixStream>);

/// A name for one authored test, kept across its reloads: the process keys its storage by it.
pub(crate) fn next_case() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    (u64::from(std::process::id()) << 24) | NEXT.fetch_add(1, Ordering::Relaxed)
}

pub(crate) fn socket() -> Option<std::ffi::OsString> {
    std::env::var_os("EXACT_TEST_MODULES")
}

impl Provider {
    fn connect(case: u64) -> Result<Option<Self>, String> {
        let Some(path) = socket() else {
            return Ok(None);
        };
        let stream = UnixStream::connect(&path)
            .map_err(|e| format!("EXACT_TEST_MODULES {}: {e}", path.display()))?;
        let mut provider = Self(BufReader::new(stream));
        provider.write(&json!({ "case": case.to_string() }))?;
        Ok(Some(provider))
    }

    fn write(&mut self, message: &Json) -> Result<(), String> {
        writeln!(self.0.get_mut(), "{message}").map_err(|e| format!("module process: {e}"))
    }

    fn read(&mut self) -> Result<Json, String> {
        let mut line = String::new();
        match self.0.read_line(&mut line) {
            Ok(0) => Err("the module process closed its socket".into()),
            Ok(_) => serde_json::from_str(&line).map_err(|e| format!("module process: {e}")),
            Err(e) => Err(format!("module process: {e}")),
        }
    }

    /// Whether the process sent more than the reply that the last call read.
    fn has_unread(&mut self) -> Result<bool, String> {
        self.0
            .get_ref()
            .set_nonblocking(true)
            .map_err(|e| format!("module process: {e}"))?;
        let unread =
            !self.0.buffer().is_empty() || self.0.fill_buf().is_ok_and(|bytes| !bytes.is_empty());
        self.0
            .get_ref()
            .set_nonblocking(false)
            .map_err(|e| format!("module process: {e}"))?;
        Ok(unread)
    }

    /// Call one operation. `fetch` answers each request the process asks for. The outer error is
    /// a fault of the process or of its answer, the inner one is the operation's own.
    fn call(
        &mut self,
        (plan, row): (&Plan, &ModulesRow),
        args: &[u8],
        prefer: Json,
        mut fetch: impl FnMut(&Json) -> Json,
    ) -> Result<Result<Vec<u8>, String>, String> {
        let source = plan.source(row.source);
        let Value::List(values) = Value::from_bytes(args).map_err(|e| e.to_string())? else {
            return Err("module arguments must form a list".into());
        };
        let args = match (values.first(), source.params.iter().next()) {
            (Some(value), Some(param)) => {
                let shape = Shape::from_plan(plan, plan.source_param(param).ty)?;
                exact_js_value::to_json(value, &shape)?
            }
            _ => json!({}),
        };
        // The next read would take it for the reply to this call.
        if self.has_unread()? {
            return Err("the module process sent a message that no call asked for".into());
        }
        self.write(&json!({ "op": operation(plan, row), "args": args, "prefer": prefer }))?;
        loop {
            let message = self.read()?;
            if let Some(request) = message.get("fetch") {
                self.write(&fetch(request))?;
                continue;
            }
            if let Some(why) = message.get("error") {
                return Ok(Err(why.as_str().unwrap_or("error").to_owned()));
            }
            let value = message
                .get("ok")
                .ok_or_else(|| format!("neither `ok` nor `error` in {message}"))?;
            let shape = Shape::from_plan(plan, source.ty)?;
            let value = exact_js_value::from_json_text(&value.to_string(), &shape)?;
            return Ok(Ok(value.to_bytes()));
        }
    }
}

fn operation(plan: &Plan, row: &ModulesRow) -> String {
    format!("{}.{}", plan.str(row.package), plan.str(row.declared))
}

impl Faults {
    /// A launch is a new process of the app, so it opens a new connection. The case stays.
    pub(crate) fn connect(&self) -> Result<(), String> {
        let case = self.lock().case;
        *self.1.lock().expect("module process") = Provider::connect(case)?;
        Ok(())
    }

    /// The process's answer to a call of the local operation `source`. None without a process,
    /// for another source, and where an `answer call` or `fail call` step answers.
    ///
    /// An app can catch an error, so a fault of the process also fails the test.
    pub(crate) fn provided(
        &self,
        plan: &Plan,
        source: &str,
        args: &[u8],
    ) -> Option<Result<Vec<u8>, String>> {
        let mut provider = self.1.lock().expect("module process");
        let provider = provider.as_mut()?;
        let row = crate::test_faults::local_modules(plan)
            .find(|row| plan.str(plan.source(row.source).name) == source)?;
        let prefer = {
            let table = self.lock();
            if table.has_double(source) {
                return None;
            }
            json!(table.prefer)
        };
        let fetch = |request: &_| self.lock().provider_fetch(request);
        let answer = provider.call((plan, row), args, prefer, fetch);
        Some(answer.unwrap_or_else(|why| {
            let why = format!("{}: {why}", operation(plan, row));
            self.lock().error(why.clone());
            Err(why)
        }))
    }
}

impl Table {
    /// Answer a request the module process made, from this test's fetch steps.
    pub(crate) fn provider_fetch(&mut self, request: &Json) -> Json {
        let text = |key: &str| request[key].as_str().unwrap_or_default().to_owned();
        let headers = request["headers"].as_object().into_iter().flatten();
        let work = Work {
            capability: CapabilityInfo {
                ticket: 0,
                session: 0,
                generation: 0,
                owner: 0,
                kind: Kind::OneShot,
            },
            target: String::new(),
            method: text("method"),
            url: text("url"),
            headers: headers
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned()))
                .collect(),
            body: text("body").into_bytes(),
            forced: false,
            cacheable: false,
        };
        let sent = (work.method.clone(), work.url.clone(), work.body.clone());
        self.requests.push(sent);
        match self.provider_reply(&work) {
            Some(Reply::Response {
                status,
                headers,
                body,
            }) => {
                let headers: serde_json::Map<_, _> =
                    headers.into_iter().map(|(k, v)| (k, v.into())).collect();
                json!({ "status": status, "headers": headers, "body": String::from_utf8_lossy(&body) })
            }
            Some(Reply::Failed { message, .. }) => json!({ "failed": message }),
            _ => {
                let why = format!(
                    "No reply for {} {}. Add `answer fetch` or `fail fetch`.",
                    work.method, work.url
                );
                self.error(why.clone());
                json!({ "failed": why })
            }
        }
    }
}
