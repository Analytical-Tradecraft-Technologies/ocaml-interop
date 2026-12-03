(* Tests the core's side of the version check, c/lib/version_check.ml.

   Its decisions are tested with made-up core and library versions through the
   module itself, which dune names Ocaml_interop_c__Version_check because the
   library's main module does not re-export it. Its frozen values are then
   read through caml_named_value, as a Rust copy of ocaml-interop reads them;
   finding them at all, from this program's initialisation, shows that
   -linkall linked the module and that it ran before this program's code. *)

module Core = Ocaml_interop_c__Version_check

(** The value registered with [Callback.register] under the given name. Its
    type is whatever the caller states. *)
external named_value : string -> 'a = "test_named_value"

let check what ok = if not ok then failwith ("check failed: " ^ what)

(** A library named [name] with the given ABI version, which accepts cores
    with ABI 2.1 or a later 2.x. *)
let library ?(name = "lib") abi =
  { Core.name; crate_version = "9.8.7"; library_abi = abi; min_core_abi = (2, 1) }

(** The core's decision on a library with ABI [abi], for a core with ABI 2.5
    that accepts libraries with ABI 2.3 or a later 2.x. *)
let decide abi =
  Core.check ~core_version:"1.2.3" ~core_abi:(2, 5) ~min_library_abi:(2, 3)
    (library abi)

let test_decisions () =
  check "same major, the oldest minor accepted" (decide (2, 3) = Ok ());
  check "same major, a newer minor than the core's" (decide (2, 9) = Ok ());
  check "same major, an older minor rejected" (Result.is_error (decide (2, 2)));
  check "an older major rejected" (Result.is_error (decide (1, 9)));
  check "a newer major rejected" (Result.is_error (decide (3, 3)));
  check "the rejection message"
    (decide (3, 0)
    = Error
        "ocaml-interop version check failed for library lib: the library \
         (ocaml-interop 9.8.7, ABI 3.0) needs core ABI 2.1 or a later 2.x; \
         the core (ocaml-interop-c 1.2.3, ABI 2.5) needs library ABI 2.3 or a \
         later 2.x; rejected by the core")

(** The values the core registers have the frozen types and agree with the
    module, and its own versions are consistent. *)
let test_advertised () =
  let version, major, minor, min_major, min_minor =
    (named_value "ocaml_interop.core.abi" : string * int * int * int * int)
  in
  check "advertised version" (version = Core.version);
  check "advertised ABI" ((major, minor) = Core.abi);
  check "advertised minimum library ABI" ((min_major, min_minor) = Core.min_library_abi);
  check "the minimum library ABI has the core's major" (min_major = major);
  check "the core accepts its own ABI" (Core.accepts ~required:(min_major, min_minor) (major, minor))

let register :
    string * string * int * int * int * int -> (unit, string) result =
  named_value "ocaml_interop.core.register"

let libraries : unit -> (string * string * int * int * int * int) list =
  named_value "ocaml_interop.core.libraries"

(** Registration through the frozen function accepts a library with the core's
    ABI, lists it once however often it registers, and rejects and leaves out
    one with another major version. *)
let test_register () =
  let major, minor = Core.abi in
  let compatible = ("compatible", "0.0.1", major, minor, major, 0) in
  check "nothing registered yet" (libraries () = []);
  check "a library with the core's ABI is accepted" (register compatible = Ok ());
  check "a second registration is accepted" (register compatible = Ok ());
  check "the library is listed once" (libraries () = [ compatible ]);
  let other_major = library ~name:"other" (major + 1, 0) in
  check "a library with another major version is rejected"
    (register (Core.to_tuple other_major)
    = Error
        (Core.rejection ~core_version:Core.version ~core_abi:Core.abi
           ~min_library_abi:Core.min_library_abi ~rejected_by:"core"
           other_major));
  check "a rejected library is not listed" (libraries () = [ compatible ])

let () =
  test_decisions ();
  test_advertised ();
  test_register ();
  print_endline "version_check: all checks passed"
