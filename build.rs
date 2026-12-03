// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

const OCAML_INTEROP_NO_CAML_STARTUP: &str = "OCAML_INTEROP_NO_CAML_STARTUP";

/// The C that ocaml-interop's Rust code calls to read OCaml runtime state
/// that is only reachable through the runtime's internal headers.
const RUNTIME_HELPERS_C: &str = "c/lib/ocaml_interop_runtime.c";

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

/// Compiles [`RUNTIME_HELPERS_C`] against the headers of the OCaml compiler
/// that `ocaml-sys` and `ocaml-boxroot-sys` also build against, found the same
/// way they find it: `OCAML_WHERE_PATH` if set, otherwise `ocamlopt -where`
/// (`OCAMLOPT` names a different `ocamlopt`).
///
/// # Panics
///
/// Panics if no OCaml compiler can be found or the C does not compile, which
/// fails the build: the Rust code needs this C at link time.
fn compile_runtime_helpers() {
    println!("cargo:rerun-if-changed={RUNTIME_HELPERS_C}");
    println!("cargo:rerun-if-env-changed=OCAML_WHERE_PATH");
    println!("cargo:rerun-if-env-changed=OCAMLOPT");
    // An opam switch change can change which ocamlopt is on PATH.
    println!("cargo:rerun-if-env-changed=OPAM_SWITCH_PREFIX");

    let ocaml_where = match std::env::var("OCAML_WHERE_PATH") {
        Ok(path) => path,
        Err(_) => {
            let ocamlopt = std::env::var("OCAMLOPT").unwrap_or_else(|_| "ocamlopt".to_owned());
            let output = std::process::Command::new(&ocamlopt)
                .arg("-where")
                .output()
                .unwrap_or_else(|error| {
                    panic!(
                        "running `{ocamlopt} -where` to find OCaml's C headers failed: \
                         {error}; install OCaml, set OCAML_WHERE_PATH, or build with \
                         the `without-ocamlopt` feature"
                    )
                });
            assert!(
                output.status.success(),
                "`{ocamlopt} -where` failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout)
                .expect("`ocamlopt -where` printed a path that is not UTF-8")
                .trim()
                .to_owned()
        }
    };

    cc::Build::new()
        .include(&ocaml_where)
        .file(RUNTIME_HELPERS_C)
        .compile("ocaml-interop-runtime");
}
