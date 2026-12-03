(* The exception that ocaml_rust_caller.ml expects a Rust panic to raise, in
   this default build. Its Rust compiles the C it needs itself, so the program
   does not link ocaml-interop-c and its [Ocaml_interop_c.Rust_panic]; as such
   a program may, it registers an exception of its own under the name that
   ocaml-interop looks up. The build-once CI job links the same tests against
   ocaml-interop-c instead, with ../prebuilt-caller/panic_exception.ml. *)

(** Raised with the panic's message when an exported Rust function panics. *)
exception Rust_panic of string

let () = Callback.register_exception "ocaml_interop.rust_panic" (Rust_panic "")
