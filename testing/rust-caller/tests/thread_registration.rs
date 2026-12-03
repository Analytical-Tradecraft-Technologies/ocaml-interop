//! Registration of Rust threads with OCaml through the shared count in
//! `c/lib/ocaml_interop_threads.c`, with one copy of ocaml-interop.
//!
//! This is its own test binary because it compares the program-wide count of
//! registered threads before and after, which other tests' threads would
//! change, and because the runtime can only be started once per process.

use ocaml_interop::internal::{
    ocaml_interop_thread_acquire, ocaml_interop_thread_release, registered_thread_count,
    thread_acquire_count,
};
use ocaml_interop::{ocaml, OCamlInt, OCamlRuntime};
// The OCaml program and runtime are linked through the library crate's build
// script, which only applies to binaries that use the library.
use rust_caller as _;

// `twice`, registered by `ocaml/callable.ml`. The `ocaml!` macro does not
// accept doc comments on the functions it declares.
ocaml! {
    fn twice(num: OCamlInt) -> OCamlInt;
}

/// Calls OCaml's `twice` on 21 from the calling thread, which must not hold
/// the runtime lock, and returns the result.
fn call_ocaml() -> i64 {
    OCamlRuntime::with_domain_lock(|cr| twice(cr, &21).to_rust(cr))
}

/// A thread this crate registers holds one acquire for as long as it lives,
/// however often it enters OCaml, including from inside a call that released
/// the runtime lock. Further acquires, standing in for another copy of
/// ocaml-interop, nest inside it, and the thread stays registered until the
/// last release, which this crate's guard makes when the thread exits. The
/// thread that started the runtime belongs to OCaml and is never counted as
/// registered by ocaml-interop.
#[test]
fn nested_acquires_keep_a_thread_registered_until_the_last_release() {
    let runtime = OCamlRuntime::init().expect("init the OCaml runtime");
    let registered = registered_thread_count();

    assert_eq!(call_ocaml(), 42);
    assert_eq!(
        thread_acquire_count(),
        1,
        "the runtime's thread acquired once"
    );
    assert_eq!(
        registered_thread_count(),
        registered,
        "the runtime's thread is OCaml's own"
    );

    std::thread::spawn(move || {
        assert_eq!(thread_acquire_count(), 0, "a new thread has no acquire");
        let nested = OCamlRuntime::with_domain_lock(|cr| {
            cr.releasing_runtime(call_ocaml) + twice(cr, &1).to_rust::<i64>(cr)
        });
        assert_eq!(nested, 44);
        assert_eq!(thread_acquire_count(), 1, "one acquire per copy and thread");
        assert_eq!(registered_thread_count(), registered + 1, "registered");

        // SAFETY: the runtime is running, this thread does not hold the
        // runtime lock, and the acquire is released below on this thread.
        let newly_registered = unsafe { ocaml_interop_thread_acquire() };
        assert_eq!(
            newly_registered, 0,
            "an acquired thread is not registered again"
        );
        assert_eq!(thread_acquire_count(), 2);
        assert_eq!(call_ocaml(), 42);
        // SAFETY: releases the acquire made above, on the same thread.
        unsafe { ocaml_interop_thread_release() };
        assert_eq!(thread_acquire_count(), 1);
        assert_eq!(
            registered_thread_count(),
            registered + 1,
            "still registered"
        );
        assert_eq!(call_ocaml(), 42);
    })
    .join()
    .expect("the registered thread panicked");

    assert_eq!(
        registered_thread_count(),
        registered,
        "the thread was unregistered when it exited"
    );
    drop(runtime);
}
