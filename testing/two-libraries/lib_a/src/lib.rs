//! Library A of the two-library test: the functions from
//! `shared/library.rs`, and those of `shared/threads.rs` in [`threads`], named
//! with the `two_libraries_a_` prefix; and, in [`teardown`], functions that
//! only library A has.

include!("../../shared/library.rs");

two_libraries_exports! {
    install_panic_hook: two_libraries_a_install_panic_hook,
    panic_count: two_libraries_a_panic_count,
    panic: two_libraries_a_panic,
    catch_own_panic: two_libraries_a_catch_own_panic,
    call_ocaml: two_libraries_a_call_ocaml,
    boxroot_check: two_libraries_a_boxroot_check,
    threads_call_ocaml: two_libraries_a_threads_call_ocaml,
    on_thread: two_libraries_a_on_thread,
}

/// Library A's thread registration test functions.
mod threads;

/// Library A's functions for the Boxroot teardown test.
mod teardown;
