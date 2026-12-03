/* Registration of threads with the OCaml runtime, shared by every copy of
   ocaml-interop in a program, and the core's global setup mutex.

   Each Rust library linked into an OCaml program may carry its own hidden
   copy of ocaml-interop (see docs/multiple-rust-libraries.md), and each copy
   registers a thread with OCaml when that thread first enters OCaml through
   it. OCaml does not count registrations: caml_c_thread_register returns 0
   when the thread is already registered, and caml_c_thread_unregister
   detaches the thread whoever registered it. If each copy registered and
   unregistered the thread itself, the first copy to release it at thread
   exit would detach it while the other copies may still use it.

   This file is linked once per program, so it can count. A thread is
   registered by its first ocaml_interop_thread_acquire and unregistered by
   its last ocaml_interop_thread_release, and only if that first acquire is
   what registered it: threads that OCaml created, or that something else
   registered, are left alone.

   Platform choices:
   - The per-thread count lives in a thread-specific-data slot (a pthread key,
     or a Win32 TLS index) created without a destructor. Its value stays
     readable until the thread is gone, so a release from a Rust thread-local
     destructor at thread exit still sees it, whatever order the C library,
     Rust and winpthreads run their own per-thread cleanups in. C11
     _Thread_local storage is emulated by MinGW (emutls) and may be freed
     before a Rust destructor runs.
   - The mutex is a pthread mutex, or a Win32 slim reader/writer lock, both
     statically initialised. C11 <threads.h> is missing on macOS.

   This file is compiled by ocaml-interop's build script in a default build,
   and by dune, as part of the ocaml_interop_c library, in a build with the
   `without-ocamlopt` feature. */

#if defined(_WIN32)
/* Slim reader/writer locks need Windows Vista's API. */
#if !defined(_WIN32_WINNT) || _WIN32_WINNT < 0x0600
#undef _WIN32_WINNT
#define _WIN32_WINNT 0x0600
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#else
#include <pthread.h>
#endif

#include <limits.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#define CAML_NAME_SPACE
#include <caml/mlvalues.h>
#include <caml/threads.h>

#include "ocaml_interop.h"

/* Prints [message], prefixed with this library's name, and aborts the
   process. Used for violated invariants (a programmer error, or the OCaml
   runtime detaching a thread behind this file's back): continuing would run
   OCaml on a thread in the wrong state, which corrupts memory instead of
   failing. */
static void fatal(const char *message)
{
  fprintf(stderr, "ocaml-interop-c: %s\n", message);
  fflush(stderr);
  abort();
}

/* The global setup mutex.

   Rule: never call into OCaml, allocate an OCaml value, or take an OCaml
   domain lock while holding it. Code that holds a domain lock may take this
   mutex, so a thread that held the mutex and then waited for a domain lock
   could deadlock with it. Everything done under it is plain C and finishes
   quickly. */

#if defined(_WIN32)
static SRWLOCK setup_mutex = SRWLOCK_INIT;

void ocaml_interop_setup_lock(void) { AcquireSRWLockExclusive(&setup_mutex); }

void ocaml_interop_setup_unlock(void)
{
  ReleaseSRWLockExclusive(&setup_mutex);
}
#else
static pthread_mutex_t setup_mutex = PTHREAD_MUTEX_INITIALIZER;

void ocaml_interop_setup_lock(void)
{
  if (pthread_mutex_lock(&setup_mutex) != 0)
    fatal("cannot lock the setup mutex");
}

void ocaml_interop_setup_unlock(void)
{
  if (pthread_mutex_unlock(&setup_mutex) != 0)
    fatal("cannot unlock the setup mutex");
}
#endif

/* How many threads ocaml_interop_thread_acquire has registered with OCaml
   and ocaml_interop_thread_release has not yet unregistered. Guarded by the
   setup mutex. */
static int registered_threads = 0;

/* Each thread's registration state, kept in one thread-specific-data slot
   as an unsigned integer: the number of acquires not yet released, shifted
   left by one, with the low bit set while the thread is registered with
   OCaml by this file (so this file must unregister it). An unset slot reads
   as 0: never acquired. */

/* The low bit of a thread's state: registered by this file. */
#define REGISTERED_HERE ((uintptr_t)1)

/* The largest count a thread's state holds. ocaml_interop_thread_acquire_count
   returns it as an int. */
#define MAX_ACQUIRES ((uintptr_t)INT_MAX)

/* Set, with release ordering, once the slot has been created. */
static atomic_int slot_created = 0;

#if defined(_WIN32)
static DWORD slot;
#else
static pthread_key_t slot;
#endif

/* Creates the slot on first use, under the setup mutex so that it is created
   once. Later calls only load the flag. Aborts if the system has no slot
   left. */
static void ensure_slot(void)
{
  if (atomic_load_explicit(&slot_created, memory_order_acquire)) return;
  ocaml_interop_setup_lock();
  if (!atomic_load_explicit(&slot_created, memory_order_relaxed)) {
#if defined(_WIN32)
    slot = TlsAlloc();
    if (slot == TLS_OUT_OF_INDEXES)
      fatal("cannot allocate a thread-local storage index");
#else
    /* No destructor: the value must survive until the thread is gone, and
       there is nothing to free. */
    if (pthread_key_create(&slot, NULL) != 0)
      fatal("cannot create a thread-specific data key");
#endif
    atomic_store_explicit(&slot_created, 1, memory_order_release);
  }
  ocaml_interop_setup_unlock();
}

/* The calling thread's state. */
static uintptr_t get_state(void)
{
  ensure_slot();
#if defined(_WIN32)
  /* TlsGetValue clears the thread's last-error code on success; keep the
     caller's. */
  DWORD last_error = GetLastError();
  uintptr_t state = (uintptr_t)TlsGetValue(slot);
  SetLastError(last_error);
  return state;
#else
  return (uintptr_t)pthread_getspecific(slot);
#endif
}

/* Stores the calling thread's state. Aborts if it cannot, since the thread's
   registration would then be forgotten. */
static void set_state(uintptr_t state)
{
  ensure_slot();
#if defined(_WIN32)
  if (!TlsSetValue(slot, (LPVOID)state))
    fatal("cannot store a thread's registration state");
#else
  if (pthread_setspecific(slot, (void *)state) != 0)
    fatal("cannot store a thread's registration state");
#endif
}

/* Adds [delta], 1 or -1, to registered_threads under the setup mutex. */
static void count_registered_thread(int delta)
{
  ocaml_interop_setup_lock();
  int updated = registered_threads + delta;
  if (updated >= 0) registered_threads = updated;
  ocaml_interop_setup_unlock();
  if (updated < 0) fatal("more threads unregistered than registered");
}

int ocaml_interop_thread_acquire(void)
{
  uintptr_t state = get_state();
  uintptr_t count = state >> 1;
  if (count >= MAX_ACQUIRES)
    fatal("ocaml_interop_thread_acquire: too many acquires on one thread");
  if (count > 0 || (state & REGISTERED_HERE)) {
    /* Already acquired on this thread, or still registered by this file
       after a final release that could not unregister (see
       ocaml_interop_thread_release): the registration stands. */
    set_state(((count + 1) << 1) | (state & REGISTERED_HERE));
    return 0;
  }
  /* The first acquire on this thread. Registering takes the domain lock, so
     the setup mutex is not held here. 0 means OCaml already knows the
     thread (it created it, or something else registered it), or that it
     could not register it. */
  int registered = caml_c_thread_register() == 1;
  set_state(((uintptr_t)1 << 1) | (registered ? REGISTERED_HERE : 0));
  if (registered) count_registered_thread(1);
  return registered;
}

void ocaml_interop_thread_release(void)
{
  uintptr_t state = get_state();
  uintptr_t count = state >> 1;
  if (count == 0)
    fatal("ocaml_interop_thread_release called more often than "
          "ocaml_interop_thread_acquire on this thread");
  if (count > 1 || !(state & REGISTERED_HERE)) {
    set_state(((count - 1) << 1) | (state & REGISTERED_HERE));
    return;
  }
  /* The last release of a thread this file registered. */
  if (Caml_state_opt != NULL) {
    /* The thread holds its domain lock, which caml_c_thread_unregister
       would wait for forever. This happens when a thread ends the process
       from inside OCaml (Stdlib.exit), since exit runs the calling thread's
       thread-local destructors on some platforms. The thread stays
       registered, and remembered as registered here, so that a later
       acquire and release on it still unregister it. */
    set_state(REGISTERED_HERE);
    return;
  }
  set_state(0);
  /* Unregistering takes the domain lock, so the setup mutex is not held. */
  if (caml_c_thread_unregister() != 1)
    fatal("ocaml_interop_thread_release: the thread was unregistered from "
          "OCaml by something else while ocaml-interop still had it "
          "registered");
  count_registered_thread(-1);
}

int ocaml_interop_thread_acquire_count(void)
{
  return (int)(get_state() >> 1);
}

int ocaml_interop_registered_thread_count(void)
{
  ocaml_interop_setup_lock();
  int count = registered_threads;
  ocaml_interop_setup_unlock();
  return count;
}

int ocaml_interop_other_registered_thread_count(void)
{
  /* Read before taking the mutex: get_state may take it to create the slot,
     and it is not reentrant. The calling thread's own state cannot change
     meanwhile. */
  int self = (get_state() & REGISTERED_HERE) != 0;
  ocaml_interop_setup_lock();
  int count = registered_threads;
  ocaml_interop_setup_unlock();
  return count - self;
}
