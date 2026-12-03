/* C helpers that the `ocaml-sys` crate declares. Its build script normally
   compiles them, but it is skipped when ocaml-interop is built with the
   `without-ocamlopt` feature, so they are compiled here instead, against the
   headers of the OCaml compiler that links the program. Each one wraps a
   macro from <caml/mlvalues.h>, which Rust cannot call directly. */

#define CAML_NAME_SPACE
#include <caml/mlvalues.h>

#include "boxroot.h"

void caml_sys_store_double_val(value v, double d) { Store_double_val(v, d); }

double caml_sys_double_val(value v) { return Double_val(v); }

double caml_sys_double_field(value v, mlsize_t i)
{
  return Double_flat_field(v, i);
}

void caml_sys_store_double_field(value v, mlsize_t i, double d)
{
  Store_double_flat_field(v, i, d);
}

/* Caml_state_opt rather than Caml_state: OCamlRuntime::with_domain_lock calls
   this to test whether the thread holds the runtime lock, so a null result is
   expected, and Caml_state asserts that it is non-null in DEBUG builds. The
   two are otherwise identical. */
caml_domain_state *caml_sys_get_domain_state(void) { return Caml_state_opt; }

/* Defined in ocaml_interop_runtime.c; ocaml-interop declares it on the Rust
   side. */
int ocaml_interop_runtime_started(void);

/* Called once by the library's OCaml module when the program starts. Its only
   job is to make the linker keep this object, boxroot.c and
   ocaml_interop_runtime.c. They are linked from the library's static archive,
   and their symbols are otherwise only used by the Rust archive. A linker that
   reads archives once, in order, such as GNU ld, would drop them if that
   archive comes later on the command line. Referring to boxroot_setup and
   ocaml_interop_runtime_started from here, and to this function from OCaml,
   keeps all three objects (boxroot.c in turn needs the other two Boxroot
   files). */
value ocaml_interop_c_link(value unit)
{
  static bool (*volatile keep_boxroot)(void) = &boxroot_setup;
  static int (*volatile keep_runtime)(void) = &ocaml_interop_runtime_started;
  (void)keep_boxroot;
  (void)keep_runtime;
  (void)unit;
  return Val_unit;
}
