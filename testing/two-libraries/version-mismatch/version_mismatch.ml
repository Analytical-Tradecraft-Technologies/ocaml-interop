(* Bindings to the version-mismatch test's Rust (src/lib.rs). Unlike a real
   library, this module runs no check when it is initialised: the test and
   startup_failure.ml choose which check to run. *)

(** Runs the check with the versions this copy of ocaml-interop really
    advertises. *)
external check_compatible : unit -> unit = "version_mismatch_check_compatible"

(** Runs the check as a library with the next major ABI version. *)
external check_newer_library_major : unit -> unit
  = "version_mismatch_check_newer_library_major"

(** Runs the check as a library that needs a newer minor core ABI version. *)
external check_needs_newer_core_minor : unit -> unit
  = "version_mismatch_check_needs_newer_core_minor"

(** Runs the check as a library that needs the next major core ABI version. *)
external check_needs_other_core_major : unit -> unit
  = "version_mismatch_check_needs_other_core_major"

(** Returns 42 once a check has passed, and raises before. *)
external answer : unit -> int = "version_mismatch_answer"
