(* Library B of the two-library test: bindings to its Rust functions, which
   ../shared/library.rs defines and src/lib.rs names. The Rust raises
   panics as the exception registered as "rust_panic_exn". *)

(** Checks library B's copy of ocaml-interop against the shared core, and
    stops the program if they are incompatible. It runs first: until it has
    passed, every other function of library B's Rust panics. *)
external ocaml_interop_check : unit -> unit
  = "two_libraries_b_ocaml_interop_check"

let () = ocaml_interop_check ()

(** Makes library B's Rust panic hook count panics instead of printing them. *)
external install_panic_hook : unit -> unit
  = "two_libraries_b_install_panic_hook"

(** The panics library B's hook has counted. *)
external panic_count : unit -> int = "two_libraries_b_panic_count"

(** Panics in library B's Rust with the given message. *)
external panic : string -> unit = "two_libraries_b_panic"

(** Panics and catches it inside library B's Rust; true if it was caught. *)
external catch_own_panic : unit -> bool = "two_libraries_b_catch_own_panic"

(** Calls the closure from library B's Rust, then panics and catches that in
    library B. Returns the closure's result. *)
external call_ocaml : (unit -> int) -> int = "two_libraries_b_call_ocaml"

(** [boxroot_check f n] roots [n] strings with Boxroot in library B's Rust,
    calls [f], and returns whether every root still holds its string. *)
external boxroot_check : (unit -> unit) -> int -> bool
  = "two_libraries_b_boxroot_check"

external threads_call_ocaml_registered : int -> int
  = "two_libraries_b_threads_call_ocaml"

(** [threads_call_ocaml n f] calls [f i] for each [i] below [n], each from its
    own thread spawned by library B's Rust, which panics and catches it before
    the call. Returns the sum of the results. *)
let threads_call_ocaml count f =
  Callback.register "two_libraries_b_on_thread" f;
  threads_call_ocaml_registered count

(** [thread_exit_order plan] runs [plan] on a new thread spawned by library
    B's Rust and waits for it to exit. Each character is a step: [h] first
    uses library B's root-holding thread-local, [e] enters OCaml through
    library B, roots a string in that thread-local and first uses a probe
    thread-local; [H] and [E] do the same in the other library. The
    thread-locals' destructors check the thread's registration at exit; see
    [exit_checks]. *)
external thread_exit_order : string -> unit = "two_libraries_b_thread_exit_order"

(** Library B's destructor checks that passed, that failed, and the roots
    its destructors released, since the program started. *)
external exit_checks : unit -> int * int * int = "two_libraries_b_exit_checks"

(** [reenter f i] releases the runtime lock in library B's Rust, enters
    OCaml again through library B, reads the count of registered threads
    there, and returns [f i]. *)
external reenter : (int -> int) -> int -> int = "two_libraries_b_reenter"

(** How many threads the shared C has registered with OCaml and not yet
    unregistered; the same whichever library is asked. *)
external registered_threads : unit -> int = "two_libraries_b_registered_threads"

(** [watchdog_start seconds] aborts the program, from a Rust thread that
    never touches OCaml, unless [watchdog_stop] is called within [seconds]. *)
external watchdog_start : int -> unit = "two_libraries_b_watchdog_start"

(** Stops the watchdog started by [watchdog_start]. *)
external watchdog_stop : unit -> unit = "two_libraries_b_watchdog_stop"
