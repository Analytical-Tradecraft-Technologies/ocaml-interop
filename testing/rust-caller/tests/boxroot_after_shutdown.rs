//! Dropping a [`BoxRoot`] after the OCaml runtime has shut down.
//!
//! Shutting the runtime down tears Boxroot down, which frees every pool, so a
//! root that is still alive then points into freed memory. This is its own
//! test binary because the runtime can only be started once per process.

use ocaml_interop::{BoxRoot, OCaml, OCamlRuntime, ToOCaml};
// The OCaml program and runtime are linked through the library crate's build
// script, which only applies to binaries that use the library.
use rust_caller as _;

/// Set in the environment of the child process that runs the scenario.
const CHILD_ENV: &str = "OCAML_INTEROP_BOXROOT_AFTER_SHUTDOWN_CHILD";

/// Roots a value, shuts the runtime down, then drops the root.
fn drop_root_after_shutdown() {
    let guard = OCamlRuntime::init().expect("init the OCaml runtime");
    let root: BoxRoot<String> = OCamlRuntime::with_domain_lock(|cr| {
        let value: OCaml<String> = "rooted".to_ocaml(cr);
        value.root()
    });
    drop(guard);
    drop(root);
}

/// A write into freed memory rarely fails by itself, so on macOS the scenario
/// runs in a child process under Guard Malloc, which makes freed memory
/// inaccessible. Elsewhere it runs in this process and only catches a crash.
#[test]
fn boxroot_dropped_after_shutdown() {
    const GUARD_MALLOC: &str = "/usr/lib/libgmalloc.dylib";
    let under_guard_malloc =
        cfg!(target_os = "macos") && std::path::Path::new(GUARD_MALLOC).exists();
    if std::env::var_os(CHILD_ENV).is_some() || !under_guard_malloc {
        drop_root_after_shutdown();
        return;
    }
    let status = std::process::Command::new(std::env::current_exe().expect("test binary path"))
        .args([
            "--exact",
            "boxroot_dropped_after_shutdown",
            "--test-threads=1",
        ])
        .env(CHILD_ENV, "1")
        .env("DYLD_INSERT_LIBRARIES", GUARD_MALLOC)
        .status()
        .expect("run the scenario under Guard Malloc");
    assert!(
        status.success(),
        "dropping a BoxRoot after shutdown failed under Guard Malloc: {status}"
    );
}
