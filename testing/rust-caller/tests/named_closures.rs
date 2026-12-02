//! Looking up OCaml functions registered with `Callback.register`.
//!
//! This is its own test binary so that a crash while looking up a value is
//! reported on its own, and because the runtime starts once per process.

use ocaml_interop::{ocaml, OCamlInt, OCamlRuntime};
// The OCaml program and runtime are linked through the library crate's build
// script, which only applies to binaries that use the library.
use rust_caller as _;

// `is_even` and `is_odd` are defined together with `let rec ... and ...` in
// `ocaml/callable.ml`, so `is_odd` is an infix pointer into `is_even`'s
// closure block. `not_a_closure` is registered as the integer 0.
ocaml! {
    fn is_even(n: OCamlInt) -> bool;
    fn is_odd(n: OCamlInt) -> bool;
    fn not_a_closure(n: OCamlInt) -> bool;
}

/// Both functions of a mutually recursive pair can be called, and looking up
/// a registered value that is not a function fails cleanly.
#[test]
fn named_closures() {
    let _guard = OCamlRuntime::init().expect("init the OCaml runtime");
    OCamlRuntime::with_domain_lock(|cr| {
        assert!(is_even(cr, 4i64).to_rust::<bool>(cr));
        assert!(is_odd(cr, 7i64).to_rust::<bool>(cr));
        assert!(!is_odd(cr, 4i64).to_rust::<bool>(cr));
    });

    let not_a_closure_lookup = std::panic::catch_unwind(|| {
        OCamlRuntime::with_domain_lock(|cr| not_a_closure(cr, 1i64).to_rust::<bool>(cr))
    })
    .expect_err("calling a value that is not a function must panic");
    let message = not_a_closure_lookup
        .downcast_ref::<String>()
        .map(String::as_str)
        .unwrap_or_default();
    assert!(message.contains("not registered"), "{message}");
}
