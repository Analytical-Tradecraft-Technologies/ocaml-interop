//! `OCamlRuntime::with_domain_lock` before the runtime starts, while it runs,
//! and after it shuts down.
//!
//! This is its own test binary so that the process starts without an OCaml
//! runtime. The steps share one test because they depend on each other's
//! order, and the runtime can only be started once per process.

use ocaml_interop::{OCaml, OCamlRuntime, ToOCaml};
// The OCaml program and runtime are linked through the library crate's build
// script, which only applies to binaries that use the library.
use rust_caller as _;
use std::{panic::catch_unwind, sync::mpsc, thread, time::Duration};

/// Calls `with_domain_lock` and returns its panic message, or `None` if it
/// did not panic.
fn domain_lock_panic() -> Option<String> {
    let payload = catch_unwind(|| OCamlRuntime::with_domain_lock(|_| ())).err()?;
    Some(match payload.downcast::<String>() {
        Ok(message) => *message,
        Err(payload) => payload
            .downcast_ref::<&str>()
            .map_or_else(|| "a non-string panic".to_owned(), |m| (*m).to_owned()),
    })
}

/// Round-trips a string through the OCaml heap with the runtime lock held.
fn round_trip_through_ocaml(text: &str) -> String {
    OCamlRuntime::with_domain_lock(|cr| {
        let value: OCaml<String> = text.to_ocaml(cr);
        value.to_rust()
    })
}

#[test]
fn with_domain_lock_requires_a_running_runtime() {
    let not_running = "the OCaml runtime is not running";

    let before_init = domain_lock_panic().expect("with_domain_lock before init must panic");
    assert!(before_init.contains(not_running), "{before_init}");

    let guard = OCamlRuntime::init().expect("init the OCaml runtime");
    assert!(OCamlRuntime::init().is_err());
    // The failed call above must not have stopped this thread from entering
    // the runtime once it runs.
    assert_eq!(round_trip_through_ocaml("same thread"), "same thread");
    let from_thread = thread::spawn(|| round_trip_through_ocaml("new thread"))
        .join()
        .expect("with_domain_lock on a new thread");
    assert_eq!(from_thread, "new thread");

    // A thread that has finished its last OCaml call can outlive the runtime.
    // Keep its thread-local registration guard alive until shutdown completes.
    let (called, result) = mpsc::channel();
    let (shutdown, wait_for_shutdown) = mpsc::channel();
    let worker = thread::spawn(move || {
        called.send(round_trip_through_ocaml("worker")).unwrap();
        wait_for_shutdown.recv().unwrap();
    });
    assert_eq!(result.recv().unwrap(), "worker");

    drop(guard);
    let after_shutdown = domain_lock_panic().expect("with_domain_lock after shutdown must panic");
    assert!(after_shutdown.contains(not_running), "{after_shutdown}");

    // Joining waits for the worker's thread-local destructors to finish.
    // A direct join would hang the suite if one tried to take the domain lock.
    shutdown.send(()).unwrap();
    let (joined, done) = mpsc::channel();
    thread::spawn(move || joined.send(worker.join().is_ok()).unwrap());
    assert_eq!(done.recv_timeout(Duration::from_secs(20)), Ok(true));
}
