(* The exception that ocaml_rust_caller.ml expects a Rust panic to raise, in
   the build-once job. The Rust archive is built with `without-ocamlopt`, so
   the program links ocaml-interop-c, which defines and registers the
   exception; the tests check that one. The default build in
   ../ocaml-caller registers its own instead. *)

(** Raised with the panic's message when an exported Rust function panics. *)
exception Rust_panic = Ocaml_interop_c.Rust_panic
