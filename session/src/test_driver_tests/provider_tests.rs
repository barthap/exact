//! `EXACT_TEST_MODULES`: a process outside answers the local module operations. The variable
//! belongs to a whole process, so each test runs [`child`] in a process of its own.
use super::*;
use serde_json::{json, Value as Json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};

const APP: &str = r#"use read, plain from "local/store"
type Time = { epochAtZero: number, utcOffset: number }
component App:
  resource time = exactTime() as shape Time
  resource first = load() as shape string else empty()
  mutation got as shape string
  action ask:
    send got = plain(key="direct")
  view:
    column:
      button "Ask" press=ask testId="ask"
      text first testId="first"
      text (failed(got) ? "failed" : match got { case some(s) => s, case none => "none" }) testId="got"
      text `${time.epochAtZero}` testId="epoch"
"#;

/// The entry of the app. The bundler of the CLI turns its import into the calls of [`BUNDLE`].
const SOURCE: &str = r#"import { read } from 'local/store';
export async function load(): Promise<string> {
  try { return await read({ key: 'source' }); } catch (error) { return 'caught'; }
}
"#;

const BUNDLE: &str = r#"let done;
export function load() {
  __exact_turn_host("local/store#read", '{"key":"source"}');
  return new Promise((resolve) => { done = resolve; });
}
export function __exactLocalPump() {
  const text = __exact_turn_host("poll", "");
  if (!text) return false;
  done(text[2] === "+" ? JSON.parse(text.slice(3)) : "caught");
  return true;
}
"#;

const BUILD: crate::cli::AppBuilder = crate::cli::AppBuilder {
    typescript: |_| {
        let built = exact_js_ibex_compile::compile_module("app.ts", BUNDLE);
        Ok(built.map_err(|e| e.to_string())?.bytes)
    },
    rust: |_, _| Ok(None),
};

#[test]
#[ignore = "the other tests of this file run it in a process of its own"]
fn child() {
    let dir = PathBuf::from(std::env::var_os("LWB_TEST_DIR").unwrap());
    let outcome = crate::cli::test_with_builder(&request(&dir, "app.test.contract"), BUILD);
    std::fs::write(dir.join("outcome.json"), outcome.result.to_string()).unwrap();
}

/// Runs `test` against `APP`. `answer` gives the lines for one message, none to close the socket.
/// Returns each test's failures and every message the process got, by connection.
fn run(test: &str, answer: fn(&Json) -> Option<Json>) -> (Vec<Vec<String>>, Vec<Vec<Json>>) {
    let dir = Dir::fresh().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.0.join(name), text).unwrap();
    std::fs::create_dir_all(dir.0.join("modules/store")).unwrap();
    write(
        "modules/store/module.contract",
        "module:\n  async read(key: string) -> string\n  async plain(key: string) -> string\n",
    );
    write(
        "app.json",
        r#"{"app":{"id":"dev.exact.read","name":"Read"},"packages":["local/store"]}"#,
    );
    write("app.contract", APP);
    write("app.ts", SOURCE);
    write("app.test.contract", test);
    let socket = dir.0.join("s");
    let listener = UnixListener::bind(&socket).unwrap();
    let seen = Arc::new(Mutex::new(Vec::<Vec<Json>>::new()));
    let kept = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let kept = kept.clone();
            let index = {
                let mut all = kept.lock().unwrap();
                all.push(Vec::new());
                all.len() - 1
            };
            std::thread::spawn(move || {
                for line in BufReader::new(stream.try_clone().unwrap()).lines() {
                    let Ok(line) = line else { return };
                    let message: Json = serde_json::from_str(&line).unwrap();
                    kept.lock().unwrap()[index].push(message.clone());
                    if message.get("case").is_some() {
                        continue;
                    }
                    match answer(&message) {
                        Some(Json::String(raw)) => writeln!(stream, "{raw}").unwrap(),
                        Some(reply) => writeln!(stream, "{reply}").unwrap(),
                        None => {
                            stream.shutdown(std::net::Shutdown::Both).unwrap();
                            return;
                        }
                    }
                }
            });
        }
    });
    let ran = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "test_driver::tests::provider_tests::child",
            "--exact",
            "--ignored",
        ])
        .env("EXACT_TEST_MODULES", &socket)
        .env("LWB_TEST_DIR", &dir.0)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&ran.stdout).into_owned();
    assert!(ran.status.success(), "{said}");
    let outcome = std::fs::read_to_string(dir.0.join("outcome.json")).expect(&said);
    let outcome: Json = serde_json::from_str(&outcome).unwrap();
    let rows = outcome["tests"]
        .as_array()
        .unwrap_or_else(|| panic!("{outcome}"));
    let failures = rows
        .iter()
        .map(|row| {
            let all = row["failures"].as_array().unwrap().iter();
            all.map(|f| f.as_str().unwrap().to_owned()).collect()
        })
        .collect();
    let seen = seen.lock().unwrap().clone();
    (failures, seen)
}

fn echo(message: &Json) -> Option<Json> {
    let key = message["args"]["key"].as_str().unwrap_or("no key");
    Some(json!({ "ok": format!("{key}!") }))
}

#[test]
fn both_languages_reach_the_process_with_the_preference_of_the_test() {
    let (failures, seen) = run(
        r#"test "granted":
  prefer permission.notifications granted
  clock data
  expect text "first" == "source!"
  tap "ask"
  expect text "got" == "direct!"
test "not said":
  clock data
  expect text "first" == "source!"
"#,
        echo,
    );
    assert_eq!(failures, [Vec::<String>::new(), vec![]], "{seen:?}");
    let ops: Vec<_> = seen.iter().map(|lines| &lines[1..]).collect();
    let granted = json!({ "permission.notifications": "granted" });
    assert_eq!(
        ops,
        [
            &[
                json!({ "op": "local/store.read", "args": { "key": "source" }, "prefer": granted }),
                json!({ "op": "local/store.plain", "args": { "key": "direct" }, "prefer": granted }),
            ][..],
            &[json!({ "op": "local/store.read", "args": { "key": "source" }, "prefer": {} })][..],
        ]
    );
}

#[test]
fn a_reload_opens_a_new_connection_of_the_same_case() {
    let (failures, seen) = run(
        r#"test "one":
  clock data
  reload
  clock data
  expect text "first" == "source!"
test "two":
  clock data
"#,
        echo,
    );
    assert_eq!(failures, [Vec::<String>::new(), vec![]], "{seen:?}");
    let cases: Vec<_> = seen.iter().map(|lines| lines[0]["case"].clone()).collect();
    assert_eq!(cases.len(), 3, "{seen:?}");
    assert!(cases[0].is_string());
    assert_eq!(cases[0], cases[1]);
    assert_ne!(cases[0], cases[2]);
}

#[test]
fn an_answer_of_the_test_wins_over_the_process() {
    let (failures, seen) = run(
        r#"test "both":
  answer call "read" with "authored"
  answer call "plain" with "authored"
  clock data
  expect text "first" == "authored"
  tap "ask"
  expect text "got" == "authored"
"#,
        echo,
    );
    assert_eq!(failures, [Vec::<String>::new()], "{seen:?}");
    assert_eq!(seen[0].len(), 1, "only the case: {seen:?}");
}

#[test]
fn an_error_of_a_double_is_the_apps_own_to_handle() {
    let (failures, _) = run(
        r#"test "refused":
  clock data
  expect text "first" == "caught"
  tap "ask"
  expect text "got" == "failed"
"#,
        |_| Some(json!({ "error": "no such row" })),
    );
    assert_eq!(failures, [Vec::<String>::new()]);
}

/// The app catches the error, so the row must fail from the runner's own record.
#[test]
fn a_fault_of_the_process_fails_the_test_that_catches_it() {
    let test = r#"test "caught":
  clock data
  expect text "first" == "caught"
"#;
    for (answer, why) in [
        (
            (|_| Some(json!({}))) as fn(&Json) -> Option<Json>,
            "neither",
        ),
        (|_| Some(json!({ "ok": 7 })), "string"),
        (|_| Some(json!("not json")), "module process"),
        (|_| None, "closed its socket"),
    ] {
        let (failures, seen) = run(test, answer);
        assert_eq!(failures[0].len(), 1, "{why}: {failures:?} {seen:?}");
        assert!(failures[0][0].contains("local/store.read"), "{failures:?}");
        assert!(failures[0][0].contains(why), "{why}: {failures:?}");
    }
}

/// The second reply would be read as the answer to the next call.
#[test]
fn a_reply_that_nobody_asked_for_fails_the_next_call() {
    let (failures, _) = run(
        r#"test "two replies":
  clock data
  expect text "first" == "a"
  tap "ask"
  expect text "got" == "failed"
"#,
        |_| Some(json!("{\"ok\":\"a\"}\n{\"ok\":\"b\"}")),
    );
    assert_eq!(failures[0].len(), 1, "{failures:?}");
    assert!(
        failures[0][0].contains(
            "local/store.plain: the module process sent a message that no call asked for"
        ),
        "{failures:?}"
    );
}

#[test]
fn an_unknown_permission_value_fails_the_test() {
    let (failures, _) = run(
        "test \"typo\":\n  prefer permission.notifications grantd\n  clock data\n",
        echo,
    );
    assert!(
        failures[0][0].contains("granted, denied or prompt"),
        "{failures:?}"
    );
}

/// A module sends its own requests. The request assertions must see them.
#[test]
fn a_request_of_the_process_is_a_request_of_the_app() {
    fn ask(message: &Json) -> Option<Json> {
        if message.get("op").is_some() {
            let url = "https://a.test/x";
            return Some(
                json!({ "fetch": { "method": "POST", "url": url, "headers": {}, "body": "{\"n\":1}" } }),
            );
        }
        Some(json!({ "ok": format!("{} {}", message["status"], message["body"].as_str()?) }))
    }
    let (failures, _) = run(
        r#"answer fetch "https://a.test/x" with 201 "made"
test "seen":
  clock data
  tap "ask"
  expect text "got" == "201 made"
  expect request POST "https://a.test/x" {"n":1}
  expect fetch "https://a.test/x" times == 2
test "not none":
  clock data
  tap "ask"
  expect no requests
"#,
        ask,
    );
    assert_eq!(failures[0], Vec::<String>::new());
    assert_eq!(failures[1].len(), 1, "{failures:?}");
    assert!(
        failures[1][0].contains("expected no HTTP requests"),
        "{failures:?}"
    );
}
