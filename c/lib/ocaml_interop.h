/* Declarations of the C functions that this repository writes for
   ocaml-interop's Rust code to call, and of the setup mutex and the helpers
   that only this C uses. Boxroot, which the Rust code also calls, declares
   its own functions in boxroot.h.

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

/* Thread registration, shared by every copy of ocaml-interop in the program.
   Defined in ocaml_interop_threads.c, which explains why it exists.

   Every copy registers threads with OCaml through these functions, never by
   calling caml_c_thread_register or caml_c_thread_unregister itself. A
   thread is registered by its first acquire and unregistered by its last
   release, so it stays registered while any copy still needs it. A thread
   that OCaml created, or that something else registered, is never
   unregistered here.

   Rules for callers:
   - Call them only while the OCaml runtime is running, and only from a thread
     that does not hold an OCaml domain lock.
   - Pair each acquire with one release on the same thread. ocaml-interop
     releases from a thread-local destructor at thread exit.
   - Do not call into OCaml from a thread-local destructor. The other
     destructors of the same copy, including its registration guard, may
     already have run. Releasing a Boxroot root there is fine: boxroot_delete
     needs neither the domain lock nor a registered thread. */

/* Registers the calling thread with the OCaml runtime unless it is already
   acquired, and counts one more acquire on it. Returns 1 if this call
   registered the thread, and 0 otherwise: the thread was already acquired,
   OCaml already knew it, or OCaml could not register it
   (caml_c_thread_register returns 0 for all three, so the last cannot be
   told apart, and the thread's next call into OCaml fails instead). Never
   holds the setup mutex while OCaml registers the thread. Aborts with a
   message if the count would exceed INT_MAX. */
int ocaml_interop_thread_acquire(void);

/* Counts one fewer acquire on the calling thread, and unregisters the thread
   from OCaml when the count reaches zero, if ocaml_interop_thread_acquire
   registered it. If the thread holds its domain lock at that point, as when
   it ends the process from inside OCaml, it is left registered: unregistering
   would wait for that lock. Aborts with a message if the thread has no
   acquire left to release, or if OCaml no longer had it registered. */
void ocaml_interop_thread_release(void);

/* The number of acquires the calling thread has not released yet. For
   diagnostics and tests. */
int ocaml_interop_thread_acquire_count(void);

/* The number of threads that ocaml_interop_thread_acquire registered with
   OCaml and that are still registered. Takes the setup mutex. For
   diagnostics and tests. */
int ocaml_interop_registered_thread_count(void);

/* The number of threads that ocaml_interop_thread_acquire registered with
   OCaml and that are still registered, not counting the calling thread.
   Ocaml_interop_c.teardown refuses to run while it is not zero. Takes the
   setup mutex. Rust does not call it, so it is not in
   src/c_ffi/generated.rs. */
int ocaml_interop_other_registered_thread_count(void);

/* Prints [message], prefixed with "ocaml-interop-c: ", to stderr and aborts
   the process. Defined in ocaml_interop_threads.c. For violated invariants
   only (a programmer error, or the OCaml runtime detaching a thread behind
   this C's back), where continuing would run OCaml in the wrong state and
   corrupt memory instead of failing. Rust does not call it, so it is not in
   src/c_ffi/generated.rs. */
void ocaml_interop_fatal(const char *message);

/* The core's global setup mutex, for one-time and process-wide setup in this
   C. Rust does not call these, so they are not in src/c_ffi/generated.rs.
   Never call into OCaml, allocate an OCaml value, or take a domain lock while
   holding it: code holding a domain lock takes it too, so waiting for a
   domain lock with it held can deadlock. Not reentrant. Aborts with a
   message if locking or unlocking fails. */
void ocaml_interop_setup_lock(void);
void ocaml_interop_setup_unlock(void);

#endif /* OCAML_INTEROP_H */
