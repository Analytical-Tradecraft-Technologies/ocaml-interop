// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

const OCAML_INTEROP_NO_CAML_STARTUP: &str = "OCAML_INTEROP_NO_CAML_STARTUP";

/// The C of this repository that a program using ocaml-interop needs:
/// `ocaml_interop_runtime.c` reads OCaml runtime state that is only reachable
/// through the runtime's internal headers, and `ocaml_interop_threads.c`
/// counts each thread's registrations with OCaml, both for ocaml-interop's
/// Rust code; `ocaml_interop_teardown.c` is the Boxroot teardown that OCaml
/// programs call as `ocaml_interop_c_teardown`.
const RUNTIME_HELPERS_C: [&str; 3] = [
    "c/lib/ocaml_interop_runtime.c",
    "c/lib/ocaml_interop_threads.c",
    "c/lib/ocaml_interop_teardown.c",
];

/// The headers that [`RUNTIME_HELPERS_C`] include from `c/lib`:
/// `ocaml_interop.h` declares their functions, and the teardown includes
/// Boxroot's, which are the same release as the Boxroot that
/// `ocaml-boxroot-sys` compiles (`c/check-vendored-boxroot.sh`).
const RUNTIME_HELPERS_H: [&str; 4] = [
    "c/lib/ocaml_interop.h",
    "c/lib/boxroot.h",
    "c/lib/ocaml_hooks.h",
    "c/lib/platform.h",
];

fn main() {
    println!("cargo:rerun-if-env-changed={OCAML_INTEROP_NO_CAML_STARTUP}",);
    if std::env::var(OCAML_INTEROP_NO_CAML_STARTUP).is_ok() {
        println!("cargo:rustc-cfg=feature=\"no-caml-startup\"");
    }

    // With `without-ocamlopt`, Cargo must not run or read an OCaml compiler,
    // so the final link gets this C from the `ocaml_interop_c` dune library
    // (c/lib), compiled for the OCaml version doing that link.
    if std::env::var_os("CARGO_FEATURE_WITHOUT_OCAMLOPT").is_none() {
        compile_runtime_helpers();
    }
}

/// Compiles [`RUNTIME_HELPERS_C`] against the OCaml headers in
/// `ocaml_sys::PATH`: the directory that `ocaml-sys`'s build script found
/// (from `OCAML_WHERE_PATH`, or `ocamlopt -where`) and compiled its own C
/// against. Taking it from there runs no program here, and keeps both pieces
/// of C on one OCaml version.
///
/// This script reruns when that directory changes, because the constant is
/// part of the `ocaml-sys` build dependency, which then rebuilds this script.
///
/// # Panics
///
/// Panics if `ocaml-sys` found no headers directory or the C does not
/// compile, which fails the build: the Rust code needs this C at link time.
fn compile_runtime_helpers() {
    for file in RUNTIME_HELPERS_C.iter().chain(&RUNTIME_HELPERS_H) {
        println!("cargo:rerun-if-changed={file}");
    }

    let ocaml_where = ocaml_sys::PATH.trim();
    assert!(
        !ocaml_where.is_empty(),
        "ocaml-sys found no OCaml headers directory; install OCaml, set \
         OCAML_WHERE_PATH, or build with the `without-ocamlopt` feature"
    );

    cc::Build::new()
        .include(ocaml_where)
        .files(RUNTIME_HELPERS_C)
        .compile("ocaml-interop-runtime");
}
