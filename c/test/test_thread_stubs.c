/* Test stubs for the shared thread registration count
   (c/lib/ocaml_interop_threads.c), driven from OCaml without any Rust. Each
   scenario runs in C and returns the first check that failed as a string, or
   the empty string if all passed, so the OCaml side reports which check it
   was. */

#if defined(_WIN32)
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#else
#include <pthread.h>
#endif

#define CAML_NAME_SPACE
#include <caml/alloc.h>
#include <caml/callback.h>
#include <caml/fail.h>
#include <caml/memory.h>
#include <caml/mlvalues.h>
#include <caml/threads.h>

#include "ocaml_interop.h"

/* Evaluates to [what] from the enclosing scenario function, which returns
   the description of its first failed check, if [ok] is false. */
#define CHECK(ok, what)                                                       \
  do {                                                                        \
    if (!(ok)) return (what);                                                 \
  } while (0)

/* Calls the OCaml function registered as "test_thread_callback", which
   doubles its argument, on the calling thread, taking and releasing the
   runtime lock around it. Returns whether it answered 42 for 21. The thread
   must be registered with OCaml and must not hold the runtime lock. */
static int call_ocaml(void)
{
  caml_acquire_runtime_system();
  const value *callback = caml_named_value("test_thread_callback");
  int ok = callback != NULL && caml_callback(*callback, Val_int(21)) == Val_int(42);
  caml_release_runtime_system();
  return ok;
}

/* The scenario run on a thread created by C, which OCaml does not know:
   nested acquires and releases keep it registered until the last release,
   which unregisters it; it can then be registered again; and a final release
   made while holding the runtime lock leaves it registered, so that the
   next acquire does not register it again and the next final release
   unregisters it. */
static const char *foreign_thread_scenario(void)
{
  int base = ocaml_interop_registered_thread_count();
  CHECK(ocaml_interop_thread_acquire_count() == 0, "new thread has no acquire");

  CHECK(ocaml_interop_thread_acquire() == 1, "first acquire registers");
  CHECK(ocaml_interop_thread_acquire_count() == 1, "count after first acquire");
  CHECK(ocaml_interop_registered_thread_count() == base + 1,
        "registered threads after first acquire");
  CHECK(ocaml_interop_thread_acquire() == 0, "nested acquire does not register");
  CHECK(ocaml_interop_thread_acquire_count() == 2, "count after nested acquire");
  CHECK(call_ocaml(), "call OCaml with two acquires");

  ocaml_interop_thread_release();
  CHECK(ocaml_interop_thread_acquire_count() == 1, "count after inner release");
  CHECK(ocaml_interop_registered_thread_count() == base + 1,
        "inner release keeps the thread registered");
  CHECK(call_ocaml(), "call OCaml after the inner release");

  ocaml_interop_thread_release();
  CHECK(ocaml_interop_thread_acquire_count() == 0, "count after last release");
  CHECK(ocaml_interop_registered_thread_count() == base,
        "last release unregisters");

  CHECK(ocaml_interop_thread_acquire() == 1, "acquire after unregistering");
  CHECK(call_ocaml(), "call OCaml after registering again");

  /* A last release made while holding the runtime lock, as when a thread
     ends the process from inside OCaml. */
  caml_acquire_runtime_system();
  ocaml_interop_thread_release();
  int still_holds_lock = Caml_state_opt != NULL;
  caml_release_runtime_system();
  CHECK(still_holds_lock, "release with the lock held keeps the lock");
  CHECK(ocaml_interop_thread_acquire_count() == 0,
        "count after a release with the lock held");
  CHECK(ocaml_interop_registered_thread_count() == base + 1,
        "release with the lock held leaves the thread registered");
  CHECK(call_ocaml(), "call OCaml after a release with the lock held");
  CHECK(ocaml_interop_thread_acquire() == 0,
        "acquire of a thread left registered does not register it");
  ocaml_interop_thread_release();
  CHECK(ocaml_interop_registered_thread_count() == base,
        "a thread left registered is unregistered by its next last release");
  return "";
}

/* The outcome of foreign_thread_scenario, written by the thread that ran
   it and read after joining it. */
static const char *foreign_thread_result;

/* run_foreign_thread runs foreign_thread_scenario on a new native thread
   and waits for it, returning whether the thread could be created and
   joined. The calling thread must not hold the runtime lock, which the new
   thread takes. */
#if defined(_WIN32)
static DWORD WINAPI foreign_thread_main(LPVOID arg)
{
  (void)arg;
  foreign_thread_result = foreign_thread_scenario();
  return 0;
}

static int run_foreign_thread(void)
{
  HANDLE thread = CreateThread(NULL, 0, foreign_thread_main, NULL, 0, NULL);
  if (thread == NULL) return 0;
  int ok = WaitForSingleObject(thread, INFINITE) == WAIT_OBJECT_0;
  CloseHandle(thread);
  return ok;
}
#else
static void *foreign_thread_main(void *arg)
{
  (void)arg;
  foreign_thread_result = foreign_thread_scenario();
  return NULL;
}

static int run_foreign_thread(void)
{
  pthread_t thread;
  if (pthread_create(&thread, NULL, foreign_thread_main, NULL) != 0) return 0;
  return pthread_join(thread, NULL) == 0;
}
#endif

/* Runs foreign_thread_scenario on a new C thread, with the runtime lock
   released meanwhile, and returns its first failed check, or "". */
value test_thread_foreign(value unit)
{
  (void)unit;
  foreign_thread_result = "the thread did not run";
  caml_release_runtime_system();
  int ran = run_foreign_thread();
  caml_acquire_runtime_system();
  if (!ran) caml_failwith("cannot run a C thread");
  return caml_copy_string(foreign_thread_result);
}

/* The scenario run on a thread that OCaml created (the main thread, a
   Thread.create thread, or a domain's), with its runtime lock released:
   acquiring it registers nothing, and releasing it does not unregister it,
   which test_thread_ocaml_owned's caller checks by using OCaml on that
   thread afterwards. */
static const char *ocaml_thread_scenario(void)
{
  int base = ocaml_interop_registered_thread_count();
  CHECK(ocaml_interop_thread_acquire() == 0, "acquire does not register");
  CHECK(ocaml_interop_thread_acquire() == 0, "nested acquire does not register");
  CHECK(ocaml_interop_thread_acquire_count() == 2, "count after two acquires");
  ocaml_interop_thread_release();
  ocaml_interop_thread_release();
  CHECK(ocaml_interop_thread_acquire_count() == 0, "count after two releases");
  CHECK(ocaml_interop_registered_thread_count() == base,
        "registered threads unchanged");
  return "";
}

/* Runs ocaml_thread_scenario on the calling OCaml thread with its runtime
   lock released, and returns its first failed check, or "". */
value test_thread_ocaml_owned(value unit)
{
  (void)unit;
  caml_release_runtime_system();
  const char *result = ocaml_thread_scenario();
  caml_acquire_runtime_system();
  return caml_copy_string(result);
}

/* Releases the calling thread one more time than it acquired it, which
   ocaml_interop_thread_release must refuse by aborting the process. Only
   called in a child process. */
value test_thread_over_release(value unit)
{
  (void)unit;
  caml_release_runtime_system();
  ocaml_interop_thread_acquire();
  ocaml_interop_thread_release();
  ocaml_interop_thread_release();
  caml_acquire_runtime_system();
  return Val_unit;
}
