(* The C that ocaml-interop's Rust code expects to find at the final link when
   it is built with `default-features = false` and the `without-ocamlopt`
   feature: Boxroot, and the helpers that the `ocaml-sys` crate declares.
   That C reads OCaml's headers, so it is compiled here, by dune, for whichever
   OCaml version builds the program, while the Rust archive can be built once.
   See c/README.md. *)

external link : unit -> unit = "ocaml_interop_c_link"

(* Keeps the C objects in the link; see ocaml_interop_c_link. *)
let () = link ()
