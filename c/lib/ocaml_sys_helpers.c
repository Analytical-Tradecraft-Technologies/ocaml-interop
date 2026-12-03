/* C helpers that the `ocaml-sys` crate declares and ocaml-interop calls. Its
   build script normally compiles them, but it is skipped when ocaml-interop
   is built with the `without-ocamlopt` feature, so they are compiled here
   instead, against the headers of the OCaml compiler that links the program.
   Each one wraps a macro from the OCaml headers, which Rust cannot call
   directly. ocaml-sys also declares float helpers (caml_sys_double_val and
   friends); ocaml-interop does that work in Rust (src/mlvalues/double.rs), so
   they are not defined here. */

#define CAML_NAME_SPACE
#include <caml/mlvalues.h>

#include "ocaml_interop.h"
#include "boxroot.h"

/* Caml_state_opt rather than Caml_state: OCamlRuntime::with_domain_lock calls
   this to test whether the thread holds the runtime lock, so a null result is
   expected, and Caml_state asserts that it is non-null in DEBUG builds. The
   two are otherwise identical. */
caml_domain_state *caml_sys_get_domain_state(void) { return Caml_state_opt; }

/* Called once by the library's OCaml module when the program starts. Its only
   job is to make the linker keep this object, boxroot.c,
   ocaml_interop_runtime.c and ocaml_interop_threads.c. They are linked from
   the library's static archive, and their symbols are otherwise only used by
   the Rust archive. A linker that reads archives once, in order, such as GNU
   ld, would drop them if that archive comes later on the command line.
   Referring to boxroot_setup, ocaml_interop_runtime_started and
   ocaml_interop_thread_acquire from here, and to this function from OCaml,
   keeps all four objects (boxroot.c in turn needs the other two Boxroot
   files). */
value ocaml_interop_c_link(value unit)
{
  static bool (*volatile keep_boxroot)(void) = &boxroot_setup;
  static int (*volatile keep_runtime)(void) = &ocaml_interop_runtime_started;
  static int (*volatile keep_threads)(void) = &ocaml_interop_thread_acquire;
  (void)keep_boxroot;
  (void)keep_runtime;
  (void)keep_threads;
  (void)unit;
  return Val_unit;
}
