(* The version check between a Rust copy of ocaml-interop and the core in
   ocaml_interop_c, end to end, with the library advertising made-up versions
   (src/lib.rs). The tests run in order: the library's exported function
   refuses to run until the last check, the compatible one, has passed. *)

module V = Version_mismatch

(** The fields of a rejection message, parsed with its frozen format. *)
type rejection = {
  library : string;
  crate_version : string;
  library_abi : int * int;
  min_core_abi : int * int;
  core_version : string;
  core_abi : int * int;
  min_library_abi : int * int;
  rejected_by : string;
}

(** Parses [message] with the frozen format of a rejection message. Both
    sides format it, the core in OCaml and the library in Rust, so parsing
    both kinds with one format checks that they agree. *)
let parse_rejection message =
  Scanf.sscanf message
    "ocaml-interop version check failed for library %s@: the library \
     (ocaml-interop %s@, ABI %d.%d) needs core ABI %d.%d or a later %d.x; the \
     core (ocaml-interop-c %s@, ABI %d.%d) needs library ABI %d.%d or a later \
     %d.x; rejected by the %s%!"
    (fun library crate_version major minor needs_core_major needs_core_minor
         needs_core_major' core_version core_major core_minor
         needs_library_major needs_library_minor needs_library_major'
         rejected_by ->
      Alcotest.(check int) "the core major in the library's requirement"
        needs_core_major needs_core_major';
      Alcotest.(check int) "the library major in the core's requirement"
        needs_library_major needs_library_major';
      {
        library;
        crate_version;
        library_abi = (major, minor);
        min_core_abi = (needs_core_major, needs_core_minor);
        core_version;
        core_abi = (core_major, core_minor);
        min_library_abi = (needs_library_major, needs_library_minor);
        rejected_by;
      })

(** Runs [check], which must raise [Failure], and parses its message. *)
let rejection_of check =
  match check () with
  | () -> Alcotest.fail "the check passed"
  | exception Failure message -> parse_rejection message

(** The fields every rejection shares: this library, and the core and crate
    from one release. *)
let check_common rejection =
  Alcotest.(check string) "library" "version_mismatch" rejection.library;
  Alcotest.(check string)
    "the core and the crate have one version" rejection.core_version
    rejection.crate_version

let abi = Alcotest.(pair int int)

(** Calls the library's exported function, which must refuse to run. *)
let check_refused () =
  match V.answer () with
  | n -> Alcotest.failf "the unchecked library's function returned %d" n
  | exception e ->
      let message = Printexc.to_string e in
      let expected = "before its library ran the ocaml-interop version check" in
      let rec contains i =
        i + String.length expected <= String.length message
        && (String.sub message i (String.length expected) = expected
           || contains (i + 1))
      in
      if not (contains 0) then Alcotest.failf "unexpected exception: %s" message

let test_unchecked_library_refuses_calls () = check_refused ()

let test_core_rejects_newer_library_major () =
  let r = rejection_of V.check_newer_library_major in
  check_common r;
  Alcotest.(check string) "rejected by" "core" r.rejected_by;
  Alcotest.check abi "library ABI" (fst r.core_abi + 1, 0) r.library_abi

let test_library_rejects_older_core_minor () =
  let r = rejection_of V.check_needs_newer_core_minor in
  check_common r;
  Alcotest.(check string) "rejected by" "library" r.rejected_by;
  Alcotest.check abi "library ABI" r.core_abi r.library_abi;
  Alcotest.check abi "required core ABI"
    (fst r.core_abi, snd r.core_abi + 1)
    r.min_core_abi

let test_library_rejects_other_core_major () =
  let r = rejection_of V.check_needs_other_core_major in
  check_common r;
  Alcotest.(check string) "rejected by" "library" r.rejected_by;
  Alcotest.check abi "required core ABI" (fst r.core_abi + 1, 0) r.min_core_abi

(** A rejected check leaves the library refusing calls. *)
let test_rejections_leave_library_unchecked () = check_refused ()

let test_compatible_check_enables_library () =
  V.check_compatible ();
  Alcotest.(check int) "the exported function runs" 42 (V.answer ())

(** The whole contents of the file at [path]. *)
let read_file path = In_channel.with_open_bin path In_channel.input_all

(** A program that links only the incompatible library stops at startup,
    through OCaml's handler for uncaught exceptions, with the core's message. *)
let test_incompatible_program_stops_at_startup () =
  let stderr = "startup_failure.stderr" in
  let status =
    Sys.command
      (Printf.sprintf "./startup_failure.exe > /dev/null 2> %s" stderr)
  in
  Alcotest.(check int) "exit status of an uncaught exception" 2 status;
  let output = String.trim (read_file stderr) in
  let prefix = "Fatal error: exception Failure(\"" and suffix = "\")" in
  let length = String.length output in
  Alcotest.(check bool)
    ("output starts with " ^ prefix) true
    (String.starts_with ~prefix output);
  Alcotest.(check bool)
    ("output ends with " ^ suffix) true
    (String.ends_with ~suffix output);
  let message =
    String.sub output (String.length prefix)
      (length - String.length prefix - String.length suffix)
  in
  let r = parse_rejection message in
  check_common r;
  Alcotest.(check string) "rejected by" "core" r.rejected_by

let () =
  let open Alcotest in
  run "version mismatch"
    [
      ( "in order",
        [
          test_case "An unchecked library refuses calls" `Quick
            test_unchecked_library_refuses_calls;
          test_case "The core rejects a newer library major version" `Quick
            test_core_rejects_newer_library_major;
          test_case "The library rejects an older core minor version" `Quick
            test_library_rejects_older_core_minor;
          test_case "The library rejects another core major version" `Quick
            test_library_rejects_other_core_major;
          test_case "Rejections leave the library refusing calls" `Quick
            test_rejections_leave_library_unchecked;
          test_case "A compatible check lets the library run" `Quick
            test_compatible_check_enables_library;
        ] );
      ( "startup",
        [
          test_case "An incompatible program stops at startup" `Quick
            test_incompatible_program_stops_at_startup;
        ] );
    ]
