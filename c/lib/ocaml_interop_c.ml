(* The C that ocaml-interop's Rust code expects to find at the final link when
   it is built with `default-features = false` and the `without-ocamlopt`
   feature: Boxroot, the helpers that the `ocaml-sys` crate declares, and
   ocaml-interop's own runtime helpers; and the program-wide teardown of
   that Boxroot, which OCaml programs call as [teardown].
   That C reads OCaml's headers, so it is compiled here, by dune, for whichever
   OCaml version builds the program, while the Rust archive can be built once.
   See c/README.md. *)

(** Raised in OCaml, with the panic's message, when a Rust function exported
    with [#[ocaml_interop::export]] panics, in whichever library's Rust.

    Every Rust copy of ocaml-interop in the program looks up the name
    registered below, so every library raises this one exception. When each
    program registered its own, the last registration won, and a library
    catching its own exception missed panics raised as another library's.
    The name and the [string] payload are a contract with every Rust archive
    built against any version of this library (RUST_PANIC_EXCEPTION_NAME in
    src/lib.rs), so neither may change. Defined in this module, rather than
    one of its own, so that an uncaught panic prints as
    [Ocaml_interop_c.Rust_panic]. Registered when this module is initialised,
    which is before any library that depends on it runs. *)
exception Rust_panic of string

let () = Callback.register_exception "ocaml_interop.rust_panic" (Rust_panic "")

(** [teardown ()] tears down the Boxroot that every Rust library in the
    program shares, freeing the memory that holds Rust's roots of OCaml
    values. Optional: the system reclaims that memory when the process exits,
    so it is only worth calling to keep a leak checker quiet. Nothing calls
    it automatically, because at exit other domains and threads may still be
    using Boxroot.

    Call it once Boxroot is no longer needed, from any thread that holds its
    domain's lock (any OCaml code does), when:
    - no other domain is running (join them first);
    - no thread that a Rust library registered with OCaml is still
      registered, other than the calling one (stop such threads, like a
      library's worker threads, first); and
    - no other thread of this domain is using a Rust [BoxRoot].
    It raises [Invalid_argument] if either of the first two does not hold.
    Afterwards no thread may create or read a [BoxRoot] (creating one
    panics, raising {!Rust_panic}), though one may still be dropped, so a
    library initialised later fails its version check. The OCaml runtime
    keeps running.

    Idempotent: once Boxroot is torn down, it returns at once. See "Teardown"
    in c/README.md. *)
external teardown : unit -> unit = "ocaml_interop_c_teardown"

external link : unit -> unit = "ocaml_interop_c_link"

(* Keeps the C objects in the link; see ocaml_interop_c_link. *)
let () = link ()
