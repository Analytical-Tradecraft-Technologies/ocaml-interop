(* The core's side of the two-way version check between the shared core (this
   library, ocaml-interop-c) and each Rust copy of ocaml-interop linked into the
   program. See "The version check" in docs/part7-build-and-link-instructions.md.

   Every OCaml library that links a Rust archive built with ocaml-interop's
   `without-ocamlopt` feature carries its own copy of ocaml-interop, built from
   whichever ocaml-interop release that library chose, but shares this one
   core. Nothing at build or link time checks that the two agree, so each copy
   checks at program start, from its library's module initialisation, through
   the values this module registers with [Callback.register].

   The library is linked with -linkall, so this module is linked and
   initialised even though no other module refers to it. It is initialised
   before every library that lists ocaml-interop-c in its dune [libraries],
   because OCaml initialises a library's dependencies first.

   FROZEN INTERFACE. Copies of ocaml-interop from every past and future
   release read these values, so their names, their types and the format of
   the rejection message never change. Later releases may register further
   values under new names, but must keep registering these three:

   - "ocaml_interop.core.abi" :
       string * int * int * int * int
     The core's version, its ABI version (major, minor), and the oldest
     library ABI version it accepts (major, minor).

   - "ocaml_interop.core.register" :
       string * string * int * int * int * int -> (unit, string) result
     Called by a Rust copy, after it has accepted the core, with its library's
     name, its ocaml-interop crate version, its ABI version (major, minor) and
     the oldest core ABI version it accepts (major, minor). Returns [Ok ()]
     and records the library if the core accepts it, or [Error message] with
     the rejection message below.

   - "ocaml_interop.core.libraries" :
       unit -> (string * string * int * int * int * int) list
     The libraries the core has accepted, in the order they registered, each
     as the tuple it registered with. For diagnostics.

   The rejection message, whichever side rejects, is one line:

     ocaml-interop version check failed for library NAME: the library
     (ocaml-interop CRATE_VERSION, ABI M.m) needs core ABI M.m or a later M.x;
     the core (ocaml-interop-c VERSION, ABI M.m) needs library ABI M.m or a
     later M.x; rejected by the library|core

   (without the line breaks). The Rust side formats the same message in
   src/abi.rs when it is the side that rejects. *)

(** This core's release: the ocaml-interop release it comes from. A test in
    src/abi.rs checks that it is the crate's version. *)
let version = "0.12.0"

(** The version of the contract between the core and the Rust copies of
    ocaml-interop: the C functions they call, the values registered here, and
    what both rely on the other to do. A new minor version only adds to the
    contract; a new major version changes or removes part of it. It equals
    [LIBRARY_ABI] in src/abi.rs, which a test there checks. *)
let abi = (1, 0)

(** The oldest library ABI version this core works with. Its major version is
    always [abi]'s; its minor version rises when the core stops supporting
    libraries that lack an addition made in that minor version. *)
let min_library_abi = (1, 0)

(** [accepts ~required peer] is whether the ABI version [peer] meets the
    requirement [required]: the same major version, and at least the same
    minor version. *)
let accepts ~required:(required_major, required_minor) (major, minor) =
  major = required_major && minor >= required_minor

(** What one library registers: its name, its ocaml-interop crate version, its
    ABI version and the oldest core ABI version it accepts. *)
type library = {
  name : string;
  crate_version : string;
  library_abi : int * int;
  min_core_abi : int * int;
}

(** [rejection ~core_version ~core_abi ~min_library_abi ~rejected_by library]
    is the frozen rejection message (see the top of this file) for [library]
    and a core with the given versions, rejected by [rejected_by], which is
    ["library"] or ["core"]. *)
let rejection ~core_version ~core_abi ~min_library_abi ~rejected_by library =
  let major, minor = library.library_abi in
  let core_major, core_minor = core_abi in
  let needs_core_major, needs_core_minor = library.min_core_abi in
  let needs_library_major, needs_library_minor = min_library_abi in
  Printf.sprintf
    "ocaml-interop version check failed for library %s: the library \
     (ocaml-interop %s, ABI %d.%d) needs core ABI %d.%d or a later %d.x; the \
     core (ocaml-interop-c %s, ABI %d.%d) needs library ABI %d.%d or a later \
     %d.x; rejected by the %s"
    library.name library.crate_version major minor needs_core_major
    needs_core_minor needs_core_major core_version core_major core_minor
    needs_library_major needs_library_minor needs_library_major rejected_by

(** [check ~core_version ~core_abi ~min_library_abi library] is the core's
    decision on [library], for a core with the given versions: [Ok ()] if
    [library]'s ABI version meets [min_library_abi], and otherwise the
    rejection message. Taking the core's versions as arguments lets the tests
    try versions other than this core's. *)
let check ~core_version ~core_abi ~min_library_abi library =
  if accepts ~required:min_library_abi library.library_abi then Ok ()
  else
    Error
      (rejection ~core_version ~core_abi ~min_library_abi ~rejected_by:"core"
         library)

(** The libraries accepted so far, most recent first. Libraries normally
    register from module initialisation on the main domain, but a library
    loaded later could register from any domain, so [registry_lock] guards
    it. *)
let registered : library list ref = ref []

(** Guards [registered]. *)
let registry_lock = Mutex.create ()

(** Records [library], replacing an earlier registration under the same name,
    so that a library whose check runs twice is listed once. *)
let record library =
  Mutex.protect registry_lock (fun () ->
      registered :=
        library :: List.filter (fun l -> l.name <> library.name) !registered)

(** The tuple form of [library], as the frozen interface passes it. *)
let to_tuple { name; crate_version; library_abi; min_core_abi } =
  (name, crate_version, fst library_abi, snd library_abi, fst min_core_abi,
   snd min_core_abi)

(** The value registered as "ocaml_interop.core.register": checks the library
    described by the tuple against this core, and records it if accepted. *)
let register
    (name, crate_version, abi_major, abi_minor, min_core_major, min_core_minor)
    =
  let library =
    {
      name;
      crate_version;
      library_abi = (abi_major, abi_minor);
      min_core_abi = (min_core_major, min_core_minor);
    }
  in
  let result = check ~core_version:version ~core_abi:abi ~min_library_abi library in
  if Result.is_ok result then record library;
  result

(** The value registered as "ocaml_interop.core.libraries". *)
let libraries () =
  Mutex.protect registry_lock (fun () -> List.rev_map to_tuple !registered)

let () =
  Callback.register "ocaml_interop.core.abi"
    (version, fst abi, snd abi, fst min_library_abi, snd min_library_abi);
  Callback.register "ocaml_interop.core.register" register;
  Callback.register "ocaml_interop.core.libraries" libraries
