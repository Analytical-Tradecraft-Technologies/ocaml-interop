// The thread registration tests' side of each OCaml library in the
// two-library test, instantiated by `lib_a/src/threads.rs` and
// `lib_b/src/threads.rs` next to the functions of `library.rs`. See
// `../two_libraries.ml`.

/// Defines one library's thread registration test functions under the names
/// given. Each library invokes it in its own `threads` module.
///
/// As in `two_libraries_exports!`, every name must be unique to the library
/// and is listed in its `exports` file. `thread_step` is exported as a plain C
/// function, not bound by OCaml: the other library calls it directly, as
/// `other_thread_step`, so that one thread can use both libraries in any
/// order without going through OCaml.
macro_rules! two_libraries_thread_exports {
    (
        thread_step: $thread_step:ident,
        other_thread_step: $other_thread_step:ident,
        thread_exit_order: $thread_exit_order:ident,
        exit_checks: $exit_checks:ident,
        reenter: $reenter:ident,
        registered_threads: $registered_threads:ident,
        watchdog_start: $watchdog_start:ident,
        watchdog_stop: $watchdog_stop:ident $(,)?
    ) => {
        use ocaml_interop::{BoxRoot, OCaml, OCamlInt, OCamlRuntime, ToOCaml};
        use std::cell::RefCell;
        use std::ffi::c_int;
        use std::sync::atomic::{AtomicI64, Ordering};
        use std::sync::{mpsc, Mutex};
        use std::thread;
        use std::time::Duration;

        // Thread exit with both libraries' thread-locals
        //
        // A thread that enters OCaml through both libraries holds one
        // registration guard in each copy of ocaml-interop. Rust runs each
        // copy's thread-local destructors as a batch, in reverse order of
        // first use; which copy's batch runs first depends on the platform
        // (the earlier-started one on macOS, the later one on Linux). The
        // steps below let a test first use each library's thread-locals in
        // a chosen order, and the destructors check, as they run, that
        // OCaml has the thread registered exactly while some copy still
        // holds a guard.

        extern "C" {
            /// The other library's `thread_step`, linked by name from its
            /// archive.
            fn $other_thread_step(step: c_int);

            // OCaml's own registration functions (`caml/threads.h`), called
            // only by `registered_with_ocaml` to probe OCaml's view of the
            // thread. ocaml-interop itself registers threads through the
            // shared C instead.
            fn caml_c_thread_register() -> c_int;
            fn caml_c_thread_unregister() -> c_int;
        }

        /// `thread_step` argument: first use of this library's `HELD_ROOT`,
        /// without entering OCaml.
        const STEP_HOLD: c_int = 0;

        /// `thread_step` argument: enter OCaml through this library, root a
        /// string in `HELD_ROOT`, and first use `EXIT_PROBE`.
        const STEP_ENTER: c_int = 1;

        /// Destructor checks in this library that passed.
        static EXIT_CHECKS_PASSED: AtomicI64 = AtomicI64::new(0);
        /// Destructor checks in this library that failed.
        static EXIT_CHECKS_FAILED: AtomicI64 = AtomicI64::new(0);
        /// Roots released by this library's `HeldRoot` destructors.
        static EXIT_ROOTS_RELEASED: AtomicI64 = AtomicI64::new(0);

        /// Whether OCaml has the calling thread registered, which must not
        /// hold the runtime lock. OCaml has no query for this:
        /// `caml_c_thread_register` returns 0 without doing anything for a
        /// registered thread (systhreads is initialised, since
        /// `ocaml_interop_c` links it), and registers any other thread, which
        /// this then unregisters again. Test-only.
        fn registered_with_ocaml() -> bool {
            // SAFETY: the thread does not hold the runtime lock, the runtime
            // is running, and a thread this registers is unregistered at once.
            unsafe {
                if caml_c_thread_register() == 1 {
                    caml_c_thread_unregister();
                    false
                } else {
                    true
                }
            }
        }

        /// Counts a destructor check as passed or failed.
        fn record_exit_check(passed: bool) {
            let counter = if passed {
                &EXIT_CHECKS_PASSED
            } else {
                &EXIT_CHECKS_FAILED
            };
            counter.fetch_add(1, Ordering::SeqCst);
        }

        /// A thread-local that holds a Boxroot root, released by its
        /// destructor, possibly after every registration guard has been
        /// dropped and the thread unregistered.
        struct HeldRoot(RefCell<Option<BoxRoot<String>>>);

        impl Drop for HeldRoot {
            /// Checks that OCaml has the thread registered exactly when some
            /// copy of ocaml-interop still holds it, then releases the root.
            fn drop(&mut self) {
                let held = ocaml_interop::internal::thread_acquire_count() > 0;
                record_exit_check(registered_with_ocaml() == held);
                // Releasing a root needs neither the runtime lock nor a
                // registered thread.
                if self.0.borrow_mut().take().is_some() {
                    EXIT_ROOTS_RELEASED.fetch_add(1, Ordering::SeqCst);
                }
            }
        }

        /// A thread-local first used after this library's guard, so its
        /// destructor runs before that guard is dropped, but possibly after
        /// the other library's guard has been.
        struct ExitProbe;

        impl Drop for ExitProbe {
            /// Checks that OCaml still has the thread registered, as this
            /// library's guard has not been dropped yet. With each copy
            /// registering for itself, this failed whenever the copy that
            /// registered the thread had dropped its guard first.
            fn drop(&mut self) {
                record_exit_check(registered_with_ocaml());
            }
        }

        thread_local! {
            /// See [`HeldRoot`].
            static HELD_ROOT: HeldRoot = const { HeldRoot(RefCell::new(None)) };
            /// See [`ExitProbe`].
            static EXIT_PROBE: ExitProbe = const { ExitProbe };
        }

        /// Performs `step`, `STEP_HOLD` or `STEP_ENTER`, on the calling
        /// thread, which must not hold the runtime lock. Exported as a C
        /// function so that the other library can call it from its own
        /// threads. Panics (aborting, across `extern "C"`) on another value.
        #[no_mangle]
        pub extern "C" fn $thread_step(step: c_int) {
            match step {
                STEP_HOLD => HELD_ROOT.with(|_| {}),
                STEP_ENTER => OCamlRuntime::with_domain_lock(|cr| {
                    let root = "held".to_boxroot(cr);
                    HELD_ROOT.with(|held| *held.0.borrow_mut() = Some(root));
                    EXIT_PROBE.with(|_| {});
                }),
                _ => panic!("unknown thread step {step}"),
            }
        }

        /// Runs `plan` on a new thread and waits for it to exit. Each
        /// character is a step: `h` and `e` are `STEP_HOLD` and `STEP_ENTER`
        /// in this library, `H` and `E` in the other. The thread-locals'
        /// destructors record their checks in each library's `exit_checks`.
        #[ocaml_interop::export]
        pub fn $thread_exit_order(cr: &mut OCamlRuntime, plan: OCaml<String>) {
            let plan: String = plan.to_rust();
            cr.releasing_runtime(|| {
                thread::spawn(move || {
                    for step in plan.chars() {
                        match step {
                            'h' => $thread_step(STEP_HOLD),
                            'e' => $thread_step(STEP_ENTER),
                            // SAFETY: the other library's function has this
                            // signature, and this thread does not hold the
                            // runtime lock.
                            'H' => unsafe { $other_thread_step(STEP_HOLD) },
                            'E' => unsafe { $other_thread_step(STEP_ENTER) },
                            _ => panic!("unknown step {step:?} in a thread plan"),
                        }
                    }
                })
                .join()
                .expect("a thread running a plan panicked");
            });
        }

        /// This library's destructor checks that passed and that failed, and
        /// the roots its destructors released, since the program started.
        #[ocaml_interop::export]
        pub fn $exit_checks(
            cr: &mut OCamlRuntime,
            _unit: OCaml<()>,
        ) -> OCaml<(OCamlInt, OCamlInt, OCamlInt)> {
            (
                EXIT_CHECKS_PASSED.load(Ordering::SeqCst),
                EXIT_CHECKS_FAILED.load(Ordering::SeqCst),
                EXIT_ROOTS_RELEASED.load(Ordering::SeqCst),
            )
                .to_ocaml(cr)
        }

        // Concurrent registration

        /// Releases the runtime lock, enters OCaml again through this
        /// library's `with_domain_lock`, which acquires the thread's
        /// registration through this copy, and there reads the shared count
        /// of registered threads, which takes the shared C's setup mutex
        /// while holding the runtime lock, then returns `f index`.
        #[ocaml_interop::export]
        pub fn $reenter(
            cr: &mut OCamlRuntime,
            f: BoxRoot<fn(OCamlInt) -> OCamlInt>,
            index: OCaml<OCamlInt>,
        ) -> OCaml<OCamlInt> {
            let index: i64 = index.to_rust();
            let result: i64 = cr.releasing_runtime(|| {
                OCamlRuntime::with_domain_lock(|cr| {
                    assert!(ocaml_interop::internal::registered_thread_count() >= 0);
                    match f.try_call(cr, &index) {
                        Ok(result) => result.to_rust(),
                        Err(_) => panic!("the OCaml closure raised an exception"),
                    }
                })
            });
            result.to_ocaml(cr)
        }

        /// How many threads the shared C has registered with OCaml and not
        /// yet unregistered. The same in both libraries.
        #[ocaml_interop::export]
        pub fn $registered_threads(cr: &mut OCamlRuntime, _unit: OCaml<()>) -> OCaml<OCamlInt> {
            i64::from(ocaml_interop::internal::registered_thread_count()).to_ocaml(cr)
        }

        /// The running watchdog's channel; dropping the sender stops it. See
        /// `watchdog_start`.
        static WATCHDOG: Mutex<Option<mpsc::Sender<()>>> = Mutex::new(None);

        /// Starts a watchdog thread that aborts the process unless
        /// `watchdog_stop` is called within `seconds`. It never touches
        /// OCaml, so it fires even if every OCaml thread is deadlocked,
        /// failing the test instead of hanging it. Its message goes to
        /// stderr, which Alcotest saves in the running test's output file.
        #[ocaml_interop::export]
        pub fn $watchdog_start(_cr: &mut OCamlRuntime, seconds: OCaml<OCamlInt>) {
            let seconds: i64 = seconds.to_rust();
            let timeout = Duration::from_secs(u64::try_from(seconds).expect("a negative timeout"));
            let (stop, stopped) = mpsc::channel::<()>();
            *WATCHDOG.lock().unwrap() = Some(stop);
            thread::spawn(move || {
                if let Err(mpsc::RecvTimeoutError::Timeout) = stopped.recv_timeout(timeout) {
                    eprintln!("watchdog: no progress after {seconds} s, probably a deadlock");
                    std::process::abort();
                }
            });
        }

        /// Stops the watchdog started by `watchdog_start`.
        #[ocaml_interop::export]
        pub fn $watchdog_stop(_cr: &mut OCamlRuntime, _unit: OCaml<()>) {
            // Dropping the sender wakes the watchdog thread, which exits.
            WATCHDOG.lock().unwrap().take();
        }
    };
}
