//! Library A's functions for the Boxroot teardown test (`../../teardown.ml`):
//! a thread that stays registered with OCaml through this library's copy of
//! ocaml-interop, so that the test can check that the teardown refuses to
//! run while such a thread is registered.
//!
//! Only library A has them. Both copies register threads through the one
//! count in the shared C, which is what the teardown checks, and
//! `two_libraries.ml` already checks that both libraries see that one count.

use ocaml_interop::{OCaml, OCamlRuntime};
use std::sync::{mpsc, Mutex};
use std::thread;

/// The thread that `two_libraries_a_hold_thread` started and
/// `two_libraries_a_release_thread` stops: the sender whose drop lets it
/// exit, and its handle.
static HELD_THREAD: Mutex<Option<(mpsc::Sender<()>, thread::JoinHandle<()>)>> = Mutex::new(None);

/// Starts a thread that registers with OCaml through this library's copy of
/// ocaml-interop and then waits, still registered, until
/// `two_libraries_a_release_thread`. Returns once it has registered. Panics
/// if a held thread is already running.
#[ocaml_interop::export]
pub fn two_libraries_a_hold_thread(cr: &mut OCamlRuntime, _unit: OCaml<()>) {
    let mut held = HELD_THREAD.lock().expect("the held thread's lock");
    assert!(held.is_none(), "a held thread is already running");
    let (registered_tx, registered_rx) = mpsc::channel::<()>();
    let (exit_tx, exit_rx) = mpsc::channel::<()>();
    let handle = thread::spawn(move || {
        // The first entry registers the thread, which stays registered until
        // its thread-locals are dropped at exit.
        OCamlRuntime::with_domain_lock(|_cr| ());
        registered_tx
            .send(())
            .expect("hold_thread waits for the registration");
        // Returns when `two_libraries_a_release_thread` drops the sender.
        let _ = exit_rx.recv();
    });
    // Registering takes the runtime lock, which this thread releases until
    // the new thread has registered.
    cr.releasing_runtime(|| {
        registered_rx
            .recv()
            .expect("the held thread registered with OCaml")
    });
    *held = Some((exit_tx, handle));
}

/// Lets the thread started by `two_libraries_a_hold_thread` exit, and waits
/// until it has, which unregisters it from OCaml. Panics if none is running.
#[ocaml_interop::export]
pub fn two_libraries_a_release_thread(cr: &mut OCamlRuntime, _unit: OCaml<()>) {
    let (exit_tx, handle) = HELD_THREAD
        .lock()
        .expect("the held thread's lock")
        .take()
        .expect("no held thread is running");
    drop(exit_tx);
    // Unregistering at exit takes the runtime lock, which this thread
    // releases until the held thread is gone.
    cr.releasing_runtime(|| handle.join().expect("the held thread panicked"));
}
