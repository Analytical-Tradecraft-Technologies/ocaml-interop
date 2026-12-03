(* Library A of the two-library test: bindings to its Rust functions, which
   ../shared/library.rs defines and src/lib.rs names. The Rust raises
   panics as the exception registered as "rust_panic_exn". *)

(** Checks library A's copy of ocaml-interop against the shared core, and
    stops the program if they are incompatible. It runs first: until it has
    passed, every other function of library A's Rust panics. *)
external ocaml_interop_check : unit -> unit
  = "two_libraries_a_ocaml_interop_check"

let () = ocaml_interop_check ()

(** Makes library A's Rust panic hook count panics instead of printing them. *)
external install_panic_hook : unit -> unit
  = "two_libraries_a_install_panic_hook"

(** The panics library A's hook has counted. *)
external panic_count : unit -> int = "two_libraries_a_panic_count"

(** Panics in library A's Rust with the given message. *)
external panic : string -> unit = "two_libraries_a_panic"

(** Panics and catches it inside library A's Rust; true if it was caught. *)
external catch_own_panic : unit -> bool = "two_libraries_a_catch_own_panic"

(** Calls the closure from library A's Rust, then panics and catches that in
    library A. Returns the closure's result. *)
external call_ocaml : (unit -> int) -> int = "two_libraries_a_call_ocaml"

(** [boxroot_check f n] roots [n] strings with Boxroot in library A's Rust,
    calls [f], and returns whether every root still holds its string. *)
external boxroot_check : (unit -> unit) -> int -> bool
  = "two_libraries_a_boxroot_check"

external threads_call_ocaml_registered : int -> int
  = "two_libraries_a_threads_call_ocaml"

(** [threads_call_ocaml n f] calls [f i] for each [i] below [n], each from its
    own thread spawned by library A's Rust, which panics and catches it before
    the call. Returns the sum of the results. *)
let threads_call_ocaml count f =
  Callback.register "two_libraries_a_on_thread" f;
  threads_call_ocaml_registered count
