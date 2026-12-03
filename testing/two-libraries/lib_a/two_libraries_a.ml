(* Library A of the two-library test: bindings to its Rust functions, which
   ../shared/library.rs defines and src/lib.rs names. The Rust raises
   panics as Ocaml_interop_c.Rust_panic. *)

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

(** [thread_exit_order plan] runs [plan] on a new thread spawned by library
    A's Rust and waits for it to exit. Each character is a step: [h] first
    uses library A's root-holding thread-local, [e] enters OCaml through
    library A, roots a string in that thread-local and first uses a probe
    thread-local; [H] and [E] do the same in the other library. The
    thread-locals' destructors check the thread's registration at exit; see
    [exit_checks]. *)
external thread_exit_order : string -> unit = "two_libraries_a_thread_exit_order"

(** Library A's destructor checks that passed, that failed, and the roots
    its destructors released, since the program started. *)
external exit_checks : unit -> int * int * int = "two_libraries_a_exit_checks"

(** [reenter f i] releases the runtime lock in library A's Rust, enters
    OCaml again through library A, reads the count of registered threads
    there, and returns [f i]. *)
external reenter : (int -> int) -> int -> int = "two_libraries_a_reenter"

(** How many threads the shared C has registered with OCaml and not yet
    unregistered; the same whichever library is asked. *)
external registered_threads : unit -> int = "two_libraries_a_registered_threads"

(** [watchdog_start seconds] aborts the program, from a Rust thread that
    never touches OCaml, unless [watchdog_stop] is called within [seconds]. *)
external watchdog_start : int -> unit = "two_libraries_a_watchdog_start"

(** Stops the watchdog started by [watchdog_start]. *)
external watchdog_stop : unit -> unit = "two_libraries_a_watchdog_stop"

(** Starts a thread that registers with OCaml through library A's Rust and
    stays registered until [release_thread]. Returns once it has registered.
    Only library A has this and [release_thread]. *)
external hold_thread : unit -> unit = "two_libraries_a_hold_thread"

(** Lets the thread started by [hold_thread] exit, and waits until it has
    exited and been unregistered. *)
external release_thread : unit -> unit = "two_libraries_a_release_thread"
