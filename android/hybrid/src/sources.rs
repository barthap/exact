//! Linked Rust providers hand work to a worker and post replies to the session owner.
use crate::{BootInputs, Session};
use exact_core_engine::{Capability, DataPath};
use exact_engine_api::{Call, CallFailure, Engine, Reply, Ticket, Verdict};
use exact_plan::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

#[cfg(any(feature = "ibex-carrier", exact_local_calls))]
compile_error!("only one carrier may drain app sources");

pub type SourceResult = Result<Vec<u8>, CallFailure>;
pub type SourceWake = Arc<dyn Fn() + Send + Sync>;
pub type SourceProvider = Box<dyn FnMut(&mut dyn SourceSession, u64)>;
pub type SourceFactory = fn(SourceWake) -> SourceProvider;

pub trait SourceSession {
    /// Release calls in issue order after servicing transport at the host's current time.
    fn take_source_calls(&mut self, now_ms: u64) -> Vec<Call<Capability>>;
    /// Drain revoked tickets once. Late replies still pass through capability admission.
    fn take_source_cancels(&mut self) -> Vec<Ticket>;
    /// A registered provider can answer a call only on a later turn.
    fn complete_source(&mut self, cap: &Capability, result: SourceResult, now_ms: u64) -> Verdict;
    fn publish_surface(&mut self, name: &str, json: &str) -> Verdict;
    fn source_slot(&self, name: &str) -> Option<&Value>;
}

/// Link names and a per-session provider factory into the JNI launcher.
/// The returned closure runs on the owner. Run every app function on a worker,
/// enqueue each result before calling wake(), and stop the worker on drop.
/// Link the application and host with the same Rust toolchain.
#[macro_export]
macro_rules! register_rust_sources {
    ($names:expr, $factory:expr) => {
        #[unsafe(no_mangle)]
        pub fn exact_android_source_factory() -> (&'static [&'static str], $crate::SourceFactory) {
            (&$names, |wake| Box::new(($factory)(wake)))
        }
    };
}

impl BootInputs<'_> {
    pub fn with_linked_sources(mut self, wake: SourceWake) -> Self {
        unsafe extern "Rust" {
            fn exact_android_source_factory() -> (&'static [&'static str], SourceFactory);
        }
        let (names, factory) = unsafe { exact_android_source_factory() };
        self.rust_sources = names;
        self.source_provider = Some((wake, factory));
        self
    }
}

pub(crate) fn start_provider(
    (wake, factory): (SourceWake, SourceFactory),
) -> (SourceWake, SourceProvider) {
    // Workers must not keep the Activity alive after the session closes.
    let weak = Arc::downgrade(&wake);
    let pump = factory(Arc::new(move || {
        if let Some(owner) = weak.upgrade() {
            owner();
        }
    }));
    (wake, pump)
}

// HTTP drains the engine's mixed cancellation queue. Keep only the calls handed to this provider.
#[derive(Default)]
pub(crate) struct SourceCalls {
    issued: BTreeMap<Ticket, Capability>,
    dispatching: Option<Vec<Capability>>,
}

impl Session {
    pub(crate) fn dispatch_sources(&mut self, now_ms: u64) {
        if let Some(mut provider) = self.provider.take() {
            // Make the batch eligible for delivery only after the dispatcher has returned.
            self.source_calls.dispatching = Some(Vec::new());
            (provider.1)(self, now_ms);
            let batch = self.source_calls.dispatching.take().unwrap();
            self.source_calls
                .issued
                .extend(batch.into_iter().map(|cap| (cap.ticket(), cap)));
            self.provider = Some(provider);
        }
    }
}

impl SourceSession for Session {
    fn take_source_calls(&mut self, now_ms: u64) -> Vec<Call<Capability>> {
        self.drain_engine();
        self.service_loader(now_ms);
        let mut calls = self.engine.released_calls();
        calls.retain(|call| self.engine.check_reply_admitted(&call.capability).is_ok());
        let caps = calls.iter().map(|c| c.capability.clone());
        if let Some(batch) = &mut self.source_calls.dispatching {
            batch.extend(caps);
        } else {
            self.source_calls
                .issued
                .extend(caps.map(|cap| (cap.ticket(), cap)));
        }
        calls
    }

    fn take_source_cancels(&mut self) -> Vec<Ticket> {
        self.drain_engine();
        self.source_calls
            .issued
            .extract_if(.., |_, cap| self.engine.check_reply_admitted(cap).is_err())
            .map(|(ticket, _)| ticket)
            .collect()
    }

    fn complete_source(&mut self, cap: &Capability, result: SourceResult, now_ms: u64) -> Verdict {
        self.drain_engine();
        if let Err(reason) = self.engine.check_reply_admitted(cap) {
            return reason;
        }
        if !self.source_calls.issued.contains_key(&cap.ticket()) {
            return Verdict::ReplyRefused;
        }
        let verdict = self.engine.deliver(cap, Reply::Called(result));
        if self.engine.check_reply_admitted(cap).is_err() {
            self.source_calls.issued.remove(&cap.ticket());
        }
        self.drain_engine();
        self.service_loader(now_ms);
        verdict
    }

    fn publish_surface(&mut self, name: &str, json: &str) -> Verdict {
        self.engine.set_surface_record(name, Some(json))
    }

    fn source_slot(&self, name: &str) -> Option<&Value> {
        self.engine
            .slot_by_name(name)
            .or_else(|| self.engine.derive_by_name(name))
    }
}
