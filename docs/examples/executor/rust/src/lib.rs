//! Rust side of the `OCamlExecutor` example. See `executor_example.ml`.

use ocaml_interop::{ocaml, OCaml, OCamlExecutor, OCamlList, OCamlRuntime, ToOCaml};
use std::thread;

// `make_greeting` is registered from OCaml with
// `Callback.register "make_greeting"`.
ocaml! {
    fn make_greeting(name: String) -> String;
}

/// Builds a greeting for each name on a Rust thread that is not registered
/// with OCaml, as a network client or an async runtime worker would be.
///
/// That thread cannot call OCaml itself, so it submits one job per name to an
/// executor. Meanwhile the OCaml thread that called this function runs the
/// executor's worker, which runs each job with the runtime lock held. The
/// worker returns when the Rust thread finishes and drops its executor handle.
///
/// The Rust thread blocks on each job with `wait`; async code would `.await`
/// the job instead. A long-lived program would usually run the worker on a
/// dedicated OCaml thread started with `Thread.create`.
#[ocaml_interop::export]
pub fn executor_example_greet_from_rust_thread(
    cr: &mut OCamlRuntime,
    names: OCaml<OCamlList<String>>,
) -> OCaml<OCamlList<String>> {
    let names: Vec<String> = names.to_rust();
    let (executor, worker) = OCamlExecutor::create();
    let rust_thread = thread::spawn(move || {
        names
            .into_iter()
            .map(|name| {
                executor
                    .submit(move |cr| make_greeting(cr, &name).to_rust::<String>(cr))
                    .wait()
                    .expect("the greeting job failed")
            })
            .collect::<Vec<String>>()
    });
    worker.run(cr);
    let greetings = rust_thread.join().expect("the Rust thread panicked");
    greetings.to_ocaml(cr)
}
