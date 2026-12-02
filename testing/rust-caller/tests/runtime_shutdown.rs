//! Shutting the OCaml runtime down after Boxroot has been used.
//!
//! This is its own test binary because the runtime can only be started once
//! per process, and the test ends by shutting it down.

use ocaml_interop::{ocaml, OCaml, OCamlRuntime, ToOCaml};
// The OCaml program and runtime are linked through the library crate's build
// script, which only applies to binaries that use the library.
use rust_caller as _;

// `Gc.compact`, registered by `ocaml/callable.ml`. The `ocaml!` macro does not
// accept doc comments on the functions it declares.
ocaml! {
    fn gc_compact(unit: ());
}

/// A GC on the thread that later shuts the runtime down makes Boxroot cache
/// that thread's per-domain state. Shutting down must not read that state after
/// Boxroot has freed it.
#[test]
fn shutdown_after_a_gc_scanned_boxroots() {
    let guard = OCamlRuntime::init().expect("init the OCaml runtime");
    OCamlRuntime::with_domain_lock(|cr| {
        let value: OCaml<String> = "rooted".to_ocaml(cr);
        let root = value.root();
        gc_compact(cr, ());
        assert_eq!(root.to_rust::<String>(cr), "rooted");
    });
    drop(guard);
}
