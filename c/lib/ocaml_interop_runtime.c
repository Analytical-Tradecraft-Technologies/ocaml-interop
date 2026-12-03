/* C that ocaml-interop's own Rust code calls to ask the OCaml runtime about
   its state, where the answer is only available through the runtime's
   internal headers.

   Rust cannot read those internals itself without tying its archive to one
   OCaml version: a symbol that a later release renamed or retyped would make
   every archive fail to link, or read the wrong memory, and nothing compiled
   per version could repair that. Compiled here, against the headers of the
   OCaml compiler that links the program, a change is caught by that
   compiler instead.

   This file is compiled by ocaml-interop's build script in a default build,
   and by dune, as part of the ocaml_interop_c library, in a build with the
   `without-ocamlopt` feature. */

#include <stdatomic.h>

#define CAML_NAME_SPACE
#define CAML_INTERNALS
#include <caml/mlvalues.h>
#include <caml/domain.h>

#include "ocaml_interop.h"

/* Whether the OCaml runtime has started: nonzero once caml_startup (or the
   start of a program whose main function is OCaml) has started the main
   domain, and zero before. Safe to call from any thread, with or without the
   runtime lock, and before the runtime has started.

   It does not report that the runtime has shut down, because caml_shutdown
   leaves the last domain counted (caml_domain_terminate in runtime/domain.c);
   OCamlRuntime tracks shutdown itself.

   The acquire load pairs with the runtime's update of the count when it
   starts the main domain, as in caml_domain_alone. */
int ocaml_interop_runtime_started(void)
{
  return atomic_load_explicit(&caml_num_domains_running, memory_order_acquire)
         > 0;
}
