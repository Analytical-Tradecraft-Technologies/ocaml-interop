/* Program-wide teardown of the Boxroot that every copy of ocaml-interop in an
   OCaml program shares, for OCaml programs that want Boxroot's memory freed
   before they exit (for example to keep a leak checker quiet).

   Each Rust library in a program may carry its own hidden copy of
   ocaml-interop (see docs/multiple-rust-libraries.md), but the program links
   one Boxroot, so tearing it down belongs here and not to any one copy.
   OCaml programs call it as Ocaml_interop_c.teardown, or, in a default build
   where no ocaml-interop-c library is linked, through their own
   `external teardown : unit -> unit = "ocaml_interop_c_teardown"`. Programs
   started from Rust do not call it: dropping OCamlRuntimeStartupGuard shuts
   the runtime down and then tears Boxroot down itself.

   Nothing calls it automatically, for example from at_exit. The memory it
   frees goes back to the system when the process exits anyway, and at that
   point other domains and threads, such as a Rust library's worker threads,
   may still be using Boxroot, so freeing it then could corrupt memory
   instead of saving any.

   Boxroot expects to be torn down only after the runtime has shut down.
   Here the runtime keeps running, which is safe because of what Boxroot does
   after a teardown:
   - Its GC scanning hook checks Boxroot's status and scans nothing.
   - Creating a root fails with an error (boxroot_create returns NULL) on a
     thread that has not used Boxroot before; on a thread that has, the
     inline fast path would allocate from a freed pool. ocaml-interop's
     BoxRoot::new checks the status first and panics instead, and the
     preconditions below forbid other C from creating roots.
   - Its domain termination hook looks up the terminating domain's Boxroot
     state through a per-thread cache, which still points at the freed state
     on a thread that used Boxroot before the teardown. That hook runs when
     a domain ends, including the main domain when the runtime shuts down at
     exit with OCAMLRUNPARAM=c, and would then free the pools a second time.
     So the teardown installs a hook of its own around Boxroot's that clears
     the cache first; Boxroot's hook then finds no state and does nothing.

   This file is compiled by ocaml-interop's build script in a default build,
   and by dune, as part of the ocaml_interop_c library, in a build with the
   `without-ocamlopt` feature. It relies on two internals of the vendored
   Boxroot (the cache above and its hook being called by the runtime's
   domain termination hook), so "Updating Boxroot" in c/README.md asks for it
   to be checked again after an upgrade. */

#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h> /* DIAG */

#define CAML_NAME_SPACE
#define CAML_INTERNALS
#include <caml/mlvalues.h>
#include <caml/domain.h>
#include <caml/fail.h>
#include <caml/misc.h>

#include "boxroot.h"
#include "ocaml_interop.h"

/* Boxroot's per-thread cache of the calling domain's Boxroot state, defined
   in boxroot.c as `bxr_domain_state *`, a type private to that file. Only
   null is ever stored through this declaration, and an object pointer has
   the same representation whatever it points to on every platform OCaml
   supports, so the differing pointee type does not matter. The variable has
   external linkage in Boxroot 0.4.0; an upgrade that renamed or removed it
   fails to link instead of misbehaving. */
extern _Thread_local void *bxr_cached_domain_state;

/* The domain termination hook that was installed when the teardown installed
   its own, which is Boxroot's (Boxroot installs its hook when it is set up,
   and the teardown sets it up first). Written once, under the setup mutex,
   before the teardown's hook is published; read by that hook on whichever
   thread ends a domain. The runtime's atomic load of the hook orders the
   read after the write. */
static caml_timing_hook hook_before_teardown = NULL;

/* Whether the teardown has installed forget_torn_down_boxroot_state. Guarded
   by the setup mutex. */
static int termination_hook_installed = 0;

/* The domain termination hook installed by the teardown, run by the runtime
   on the thread that ends a domain, after which no OCaml runs on it. Clears
   that thread's Boxroot state cache, so that Boxroot's hook, called next,
   finds the state gone (the teardown emptied Boxroot's table of domain
   states) rather than freeing it again. Then runs the hook it replaced,
   which also runs every hook installed before Boxroot's. Touches only the
   calling thread's cache, so it is safe on any thread. */
static void forget_torn_down_boxroot_state(void)
{
  fprintf(stderr, "DIAG hook: cache=%p previous=%p\n", bxr_cached_domain_state, (void *)hook_before_teardown); fflush(stderr);
  bxr_cached_domain_state = NULL;
  caml_timing_hook previous = hook_before_teardown;
  if (previous != NULL) previous();
}

/* Installs forget_torn_down_boxroot_state as the outermost domain
   termination hook, once per program. Plain C under the setup mutex: no
   OCaml runs and nothing is allocated while it is held. A compare-and-swap
   publishes the hook only once hook_before_teardown names the hook it
   replaces, so a hook installed concurrently by other code is kept in the
   chain, not lost. */
static void install_termination_hook(void)
{
  ocaml_interop_setup_lock();
  if (!termination_hook_installed) {
    caml_timing_hook current = atomic_load(&caml_domain_terminated_hook);
    do {
      hook_before_teardown = current;
    } while (!atomic_compare_exchange_weak(&caml_domain_terminated_hook,
                                           &current,
                                           &forget_torn_down_boxroot_state));
    termination_hook_installed = 1;
  }
  ocaml_interop_setup_unlock();
}

/* Ocaml_interop_c.teardown: tears down the program's Boxroot, freeing every
   pool of roots.

   Preconditions, which the caller must meet:
   - It holds its domain's lock, as every OCaml caller does.
   - No other domain is running. Checked: raises Invalid_argument otherwise.
     Join every domain first.
   - No thread that ocaml-interop registered with OCaml, other than the
     calling one, is still registered. Checked through the shared
     registration count: raises Invalid_argument otherwise. Such threads,
     like a Rust library's worker threads, release their registration when
     they exit, so stop them first.
   - No other thread is using a root while the teardown runs, and afterwards
     no thread creates, reads or modifies one, in Rust or in C. Not checked;
     the other threads this concerns are the calling domain's other OCaml
     threads, which may be running Rust without the domain lock. Rust's
     BoxRoot::new panics instead of creating a root, and a BoxRoot that
     outlives the teardown may still be dropped (its drop does nothing once
     Boxroot is torn down), but not read.

   Postcondition: Boxroot is torn down for the rest of the process, even if
   nothing had created a root yet, so creating one fails from then on. A
   library initialised later, such as one loaded with Dynlink, fails its
   version check, which creates a root.

   Idempotent: once Boxroot is torn down, later calls return at once without
   checking anything. Calls are serialised by the one running domain's lock,
   which every caller holds, and Boxroot's own mutex serialises its setup and
   teardown; the setup mutex guards the one-time hook installation. */
value ocaml_interop_c_teardown(value unit)
{
  (void)unit;
  if (boxroot_status() == BOXROOT_TORE_DOWN) return Val_unit;
  if (atomic_load_explicit(&caml_num_domains_running, memory_order_acquire)
      != 1)
    caml_invalid_argument(
        "Ocaml_interop_c.teardown: other domains are still running; join "
        "them first");
  if (ocaml_interop_other_registered_thread_count() != 0)
    caml_invalid_argument(
        "Ocaml_interop_c.teardown: threads that ocaml-interop registered with "
        "OCaml are still running; stop them first");
  /* Set Boxroot up if nothing has created a root yet, so that the teardown
     below is final: Boxroot only tears down from the running state, and
     otherwise a later root would set it up again. Setting up only fails
     without the domain lock, which every caller holds. */
  if (boxroot_status() == BOXROOT_NOT_SETUP && !boxroot_setup())
    ocaml_interop_fatal("Ocaml_interop_c.teardown: cannot set Boxroot up");
  /* The hook goes in before the state is freed, so that there is no moment
     at which a domain could end with only Boxroot's hook installed. (Only
     the caller's domain is running, so none can end meanwhile anyway.) */
  if (getenv("OCAML_INTEROP_DIAG_NO_HOOK") == NULL) install_termination_hook();
  fprintf(stderr, "DIAG teardown: cache=%p hook=%p\n", bxr_cached_domain_state, (void *)atomic_load(&caml_domain_terminated_hook)); fflush(stderr);
  boxroot_teardown();
  if (boxroot_status() != BOXROOT_TORE_DOWN)
    ocaml_interop_fatal("Ocaml_interop_c.teardown: Boxroot is not torn down");
  return Val_unit;
}
