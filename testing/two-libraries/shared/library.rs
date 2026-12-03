// The Rust side of each OCaml library in the two-library test, written once
// and instantiated by `lib_a/src/lib.rs` and `lib_b/src/lib.rs` with
// different function names. Each crate is built into its own staticlib, so
// each carries its own copy of Rust std and ocaml-interop; only the exported
// functions stay global after scripts/hide-symbols.sh.

/// Defines one library's exported functions under the names given.
///
/// Every name must be unique to the library, because the executable links
/// both libraries and each exported function is a global symbol. The
/// exported names are also what the library's `exports` file lists for
/// scripts/hide-symbols.sh, and what its OCaml module binds with `external`.
/// `on_thread` is not exported: it is the name under which the library's
/// OCaml module registers the function that `threads_call_ocaml` calls.
/// `thread_step` is exported as a plain C function, not bound by OCaml: the
/// other library calls it directly, as `other_thread_step`, so that one thread
/// can use both libraries in any order without going through OCaml.
macro_rules! two_libraries_exports {
    (
        install_panic_hook: $install_panic_hook:ident,
        panic_count: $panic_count:ident,
        panic: $panic:ident,
        catch_own_panic: $catch_own_panic:ident,
        call_ocaml: $call_ocaml:ident,
        boxroot_check: $boxroot_check:ident,
        threads_call_ocaml: $threads_call_ocaml:ident,
        on_thread: $on_thread:ident,
        thread_step: $thread_step:ident,
        other_thread_step: $other_thread_step:ident,
        thread_exit_order: $thread_exit_order:ident,
        exit_checks: $exit_checks:ident,
        reenter: $reenter:ident,
        registered_threads: $registered_threads:ident,
        watchdog_start: $watchdog_start:ident,
        watchdog_stop: $watchdog_stop:ident $(,)?
    ) => {
        use ocaml_interop::{ocaml, BoxRoot, OCaml, OCamlInt, OCamlRuntime, ToOCaml};
        use std::cell::RefCell;
        use std::ffi::c_int;
        use std::panic;
        use std::sync::atomic::{AtomicI64, Ordering};
        use std::sync::{mpsc, Mutex};
        use std::thread;
        use std::time::Duration;

        /// Panics seen by this library's hook since it was installed.
        static PANICS_SEEN: AtomicI64 = AtomicI64::new(0);

        // The function `threads_call_ocaml` calls on each thread, registered
        // by the library's OCaml module. (`ocaml!` takes no doc comments.)
        ocaml! {
            fn $on_thread(index: OCamlInt) -> OCamlInt;
        }

        /// Panics and catches it in this library. The panic goes through
        /// this library's hook, so it is counted.
        fn panic_and_catch() -> bool {
            panic::catch_unwind(|| panic!("caught in {}", env!("CARGO_PKG_NAME"))).is_err()
        }

        /// Panics with `message`.
        ///
        /// Declared to return `()` rather than `!`, so that an exported
        /// function can end with it without the export wrapper's code after
        /// the body becoming unreachable.
        fn panic_with(message: String) {
            panic!("{message}")
        }

        /// Replaces this library's std panic hook with one that counts
        /// panics instead of printing them. If both libraries shared one
        /// std, the second library to call this would replace the first's
        /// hook, and its count would include the first library's panics.
        #[ocaml_interop::export]
        pub fn $install_panic_hook(_cr: &mut OCamlRuntime, _unit: OCaml<()>) {
            panic::set_hook(Box::new(|_| {
                PANICS_SEEN.fetch_add(1, Ordering::SeqCst);
            }));
        }

        /// How many panics this library's hook has seen.
        #[ocaml_interop::export]
        pub fn $panic_count(cr: &mut OCamlRuntime, _unit: OCaml<()>) -> OCaml<OCamlInt> {
            PANICS_SEEN.load(Ordering::SeqCst).to_ocaml(cr)
        }

        /// Panics with `message`, which the export wrapper catches and
        /// raises as the OCaml exception registered as `"rust_panic_exn"`.
        #[ocaml_interop::export]
        pub fn $panic(_cr: &mut OCamlRuntime, message: OCaml<String>) {
            panic_with(message.to_rust());
        }

        /// Panics and catches it with `catch_unwind` inside this library.
        /// Returns whether it was caught.
        #[ocaml_interop::export]
        pub fn $catch_own_panic(cr: &mut OCamlRuntime, _unit: OCaml<()>) -> OCaml<bool> {
            panic_and_catch().to_ocaml(cr)
        }

        /// Calls `closure`, then panics and catches that inside this
        /// library, so this library unwinds after whatever the closure did,
        /// which may include the other library panicking. Returns the
        /// closure's result.
        #[ocaml_interop::export]
        pub fn $call_ocaml(
            cr: &mut OCamlRuntime,
            closure: BoxRoot<fn(()) -> OCamlInt>,
        ) -> OCaml<OCamlInt> {
            let result: i64 = match closure.try_call(cr, &()) {
                Ok(result) => result.to_rust(),
                Err(_) => panic!("the OCaml closure raised an exception"),
            };
            assert!(
                panic_and_catch(),
                "a panic after the closure was not caught"
            );
            result.to_ocaml(cr)
        }

        /// Roots `count` new strings with Boxroot, calls `between` (which
        /// may run the GC or use Boxroot from the other library), and
        /// returns whether every root still holds its string.
        #[ocaml_interop::export]
        pub fn $boxroot_check(
            cr: &mut OCamlRuntime,
            between: BoxRoot<fn(()) -> ()>,
            count: OCaml<OCamlInt>,
        ) -> OCaml<bool> {
            let count: i64 = count.to_rust();
            let expected = |i: i64| format!("{} root {i}", env!("CARGO_PKG_NAME"));
            let roots: Vec<BoxRoot<String>> =
                (0..count).map(|i| expected(i).to_boxroot(cr)).collect();
            if between.try_call(cr, &()).is_err() {
                panic!("the OCaml closure raised an exception");
            }
            let intact = (0..count)
                .zip(&roots)
                .all(|(i, root)| root.to_rust::<String>(cr) == expected(i));
            intact.to_ocaml(cr)
        }

        /// Spawns `count` Rust threads. Each panics and catches it, then
        /// registers with OCaml and calls the function registered as
        /// `on_thread` with its index. Returns the sum of the results.
        #[ocaml_interop::export]
        pub fn $threads_call_ocaml(
            cr: &mut OCamlRuntime,
            count: OCaml<OCamlInt>,
        ) -> OCaml<OCamlInt> {
            let count: i64 = count.to_rust();
            // The threads need the runtime lock to call OCaml, so this thread
            // releases it until they have all finished.
            let results: Vec<i64> = cr.releasing_runtime(|| {
                let threads: Vec<_> = (0..count)
                    .map(|index| {
                        thread::spawn(move || {
                            assert!(
                                panic_and_catch(),
                                "a panic in a spawned thread was not caught"
                            );
                            OCamlRuntime::with_domain_lock(|cr| {
                                $on_thread(cr, &index).to_rust::<i64>(cr)
                            })
                        })
                    })
                    .collect();
                threads
                    .into_iter()
                    .map(|thread| thread.join().expect("a spawned thread panicked"))
                    .collect()
            });
            results.iter().sum::<i64>().to_ocaml(cr)
        }

        // Thread exit with both libraries' thread-locals
        //
        // A thread that enters OCaml through both libraries holds one
        // registration guard in each copy of ocaml-interop, and Rust runs each
        // copy's thread-local destructors as a batch, later batches first, in
        // reverse order of first use within a batch. The steps below let a
        // test touch each library's thread-locals in a chosen order, and the
        // destructors check, as they run, that OCaml has the thread registered
        // exactly while some copy still holds a guard.

        extern "C" {
            /// The other library's `thread_step`, linked by name from its
            /// archive.
            fn $other_thread_step(step: c_int);

            // OCaml's own registration functions (`caml/threads.h`), called
            // only by `registered_with_ocaml` to probe OCaml's view of the
            // thread. ocaml-interop never calls them itself any more.
            fn caml_c_thread_register() -> c_int;
            fn caml_c_thread_unregister() -> c_int;
        }

        /// `thread_step` argument: first use of this library's `HELD_ROOT`,
        /// without entering OCaml.
        const STEP_HOLD: c_int = 0;

        /// `thread_step` argument: enter OCaml through this library, root a
        /// string in `HELD_ROOT`, and first use `EXIT_PROBE`.
        const STEP_ENTER: c_int = 1;

        /// Destructor checks that passed and failed, and roots released by
        /// destructors, in this library.
        static EXIT_CHECKS_PASSED: AtomicI64 = AtomicI64::new(0);
        static EXIT_CHECKS_FAILED: AtomicI64 = AtomicI64::new(0);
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

        /// Starts a watchdog thread that aborts the process, with a message,
        /// unless `watchdog_stop` is called within `seconds`. It never
        /// touches OCaml, so it fires even if every OCaml thread is
        /// deadlocked, failing the test instead of hanging it.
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
