/* Reads a value registered with Callback.register, as a Rust copy of
   ocaml-interop does, so the OCaml test can check the core's frozen values
   without any Rust. */

#define CAML_NAME_SPACE
#include <caml/fail.h>
#include <caml/mlvalues.h>
#include <caml/callback.h>

/* The value registered under [name], or Not_found. Its OCaml type is
   whatever the test declares, so the test states the frozen types. */
value test_named_value(value name)
{
  const value *slot = caml_named_value(String_val(name));
  if (slot == NULL) caml_raise_not_found();
  return *slot;
}
