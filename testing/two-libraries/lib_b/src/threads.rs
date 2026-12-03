//! Library B's thread registration test functions, from
//! `shared/threads.rs`, named with the `two_libraries_b_` prefix.

include!("../../shared/threads.rs");

two_libraries_thread_exports! {
    thread_step: two_libraries_b_thread_step,
    other_thread_step: two_libraries_a_thread_step,
    thread_exit_order: two_libraries_b_thread_exit_order,
    exit_checks: two_libraries_b_exit_checks,
    reenter: two_libraries_b_reenter,
    registered_threads: two_libraries_b_registered_threads,
    watchdog_start: two_libraries_b_watchdog_start,
    watchdog_stop: two_libraries_b_watchdog_stop,
}
