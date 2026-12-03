/* Declarations of the C functions that this repository writes for
   ocaml-interop's Rust code to call. Boxroot, which the Rust code also calls,
   declares its own functions in boxroot.h.

   The Rust declarations of these functions, and of Boxroot's, are generated
   from the headers by c/generate-bindings.sh, so that a signature changed
   here cannot silently disagree with the Rust side, which the linker would
   not notice. See c/README.md.

   Include this header after <caml/mlvalues.h>, which defines the types it
   uses. */

#ifndef OCAML_INTEROP_H
#define OCAML_INTEROP_H

/* Whether the OCaml runtime has started: nonzero once the main domain has
   started, and zero before. Safe to call from any thread, with or without
   the runtime lock. Defined in ocaml_interop_runtime.c. */
int ocaml_interop_runtime_started(void);

/* The calling thread's domain state, or NULL if the thread does not hold a
   domain's runtime lock. Defined in ocaml_sys_helpers.c; the `ocaml-sys`
   crate also declares it. */
caml_domain_state *caml_sys_get_domain_state(void);

#endif /* OCAML_INTEROP_H */
