// SPDX-License-Identifier: MIT

//! A separate test binary lets the host start the runtime before ocaml-interop
//! sees it. OCaml can only start once in each process.

use ocaml_interop::OCamlRuntime;
use rust_caller::twice;
use std::ptr::null;

// caml/callback.h takes an array of char_os strings.
#[cfg(windows)]
type CharOs = u16;
#[cfg(not(windows))]
type CharOs = std::ffi::c_char;

extern "C" {
    fn caml_startup(argv: *const *const CharOs);
    fn caml_enter_blocking_section_no_pending();
}

#[test]
fn init_rejects_an_ocaml_host_and_leaves_its_runtime_usable() {
    #[cfg(not(windows))]
    let program = c"program";
    #[cfg(windows)]
    let program = [u16::from(b'p'), 0];
    let argv = [program.as_ptr(), null()];
    // SAFETY: first startup in this process, with null-terminated argv.
    unsafe { caml_startup(argv.as_ptr()) };

    let Err(error) = OCamlRuntime::init() else {
        panic!("second startup must fail");
    };
    assert!(error.contains("host program"), "{error}");

    // SAFETY: the host still owns the lock from caml_startup.
    unsafe { caml_enter_blocking_section_no_pending() };
    assert_eq!(OCamlRuntime::with_domain_lock(|cr| twice(cr, 10)), 20);
}
