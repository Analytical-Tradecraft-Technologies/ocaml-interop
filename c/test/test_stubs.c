/* Test stubs that drive the vendored Boxroot, the ocaml-sys helpers and
   ocaml-interop's runtime helper directly from OCaml, without any Rust. Roots live in a fixed table and are
   identified by their index, which test code passes back and forth. */

#define CAML_NAME_SPACE
#include <stdatomic.h>
#include <caml/alloc.h>
#include <caml/fail.h>
#include <caml/memory.h>
#include <caml/mlvalues.h>

#include "boxroot.h"

/* Defined in ocaml_sys_helpers.c; ocaml-sys declares them on the Rust side. */
double caml_sys_double_val(value v);
void caml_sys_store_double_val(value v, double d);
double caml_sys_double_field(value v, mlsize_t i);
void caml_sys_store_double_field(value v, mlsize_t i, double d);

/* Defined in ocaml_interop_runtime.c; ocaml-interop declares it on the Rust
   side. */
int ocaml_interop_runtime_started(void);

#define MAX_ROOTS 65536

static boxroot roots[MAX_ROOTS];
/* Each call takes a fresh slot, so domains never share one. */
static atomic_int next_root = 0;

static boxroot *root_slot(value index)
{
  intnat i = Long_val(index);
  if (i < 0 || i >= MAX_ROOTS || roots[i] == NULL)
    caml_invalid_argument("no live root at this index");
  return &roots[i];
}

value test_root_create(value v)
{
  int i = atomic_fetch_add(&next_root, 1);
  if (i >= MAX_ROOTS) caml_failwith("too many roots");
  boxroot r = boxroot_create(v);
  if (r == NULL) caml_failwith(boxroot_error_string());
  roots[i] = r;
  return Val_int(i);
}

value test_root_get(value index) { return boxroot_get(*root_slot(index)); }

value test_root_modify(value index, value v)
{
  if (!boxroot_modify(root_slot(index), v))
    caml_failwith(boxroot_error_string());
  return Val_unit;
}

value test_root_delete(value index)
{
  boxroot *slot = root_slot(index);
  boxroot_delete(*slot);
  *slot = NULL;
  return Val_unit;
}

value test_double_val_twice(value d)
{
  return caml_copy_double(2.0 * caml_sys_double_val(d));
}

value test_double_field(value array, value index)
{
  return caml_copy_double(caml_sys_double_field(array, Long_val(index)));
}

value test_store_double_field(value array, value index, value d)
{
  caml_sys_store_double_field(array, Long_val(index), Double_val(d));
  return Val_unit;
}

/* Whether ocaml_interop_runtime_started reports the running runtime, which
   it must from inside an OCaml program. */
value test_runtime_started(value unit)
{
  (void)unit;
  return Val_bool(ocaml_interop_runtime_started() != 0);
}
