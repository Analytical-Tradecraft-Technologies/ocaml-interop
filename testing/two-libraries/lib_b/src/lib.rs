//! Library B of the two-library test: the functions from
//! `shared/library.rs`, and those of `shared/threads.rs` in [`threads`], named
//! with the `two_libraries_b_` prefix.

include!("../../shared/library.rs");

two_libraries_exports! {
    install_panic_hook: two_libraries_b_install_panic_hook,
    panic_count: two_libraries_b_panic_count,
    panic: two_libraries_b_panic,
    catch_own_panic: two_libraries_b_catch_own_panic,
    call_ocaml: two_libraries_b_call_ocaml,
    boxroot_check: two_libraries_b_boxroot_check,
    threads_call_ocaml: two_libraries_b_threads_call_ocaml,
    on_thread: two_libraries_b_on_thread,
}

/// Library B's thread registration test functions.
mod threads;
