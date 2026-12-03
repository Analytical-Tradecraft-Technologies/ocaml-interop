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
macro_rules! two_libraries_exports {
    (
        install_panic_hook: $install_panic_hook:ident,
        panic_count: $panic_count:ident,
        panic: $panic:ident,
        catch_own_panic: $catch_own_panic:ident,
        call_ocaml: $call_ocaml:ident,
        boxroot_check: $boxroot_check:ident,
        threads_call_ocaml: $threads_call_ocaml:ident,
        on_thread: $on_thread:ident $(,)?
    ) => {
        use ocaml_interop::{ocaml, BoxRoot, OCaml, OCamlInt, OCamlRuntime, ToOCaml};
        use std::panic;
        use std::sync::atomic::{AtomicI64, Ordering};
        use std::thread;

        /// Panics seen by this library's hook since it was installed.
        static PANICS_SEEN: AtomicI64 = AtomicI64::new(0);

        // The version check entry point, named after the crate
        // (`two_libraries_a_ocaml_interop_check` for library A), which the
        // library's OCaml module calls first.
        ocaml_interop::version_check!();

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
    };
}
