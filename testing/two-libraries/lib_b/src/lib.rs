//! Library B of the two-library test: the functions from
//! `shared/library.rs`, named with the `two_libraries_b_` prefix.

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
    thread_step: two_libraries_b_thread_step,
    other_thread_step: two_libraries_a_thread_step,
    thread_exit_order: two_libraries_b_thread_exit_order,
    exit_checks: two_libraries_b_exit_checks,
    reenter: two_libraries_b_reenter,
    registered_threads: two_libraries_b_registered_threads,
    watchdog_start: two_libraries_b_watchdog_start,
    watchdog_stop: two_libraries_b_watchdog_stop,
}
