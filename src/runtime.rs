// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

use std::{
    marker::PhantomData,
    ops::{Deref, DerefMut},
    sync::{
        atomic::{AtomicBool, Ordering},
        PoisonError, RwLock,
    },
};

use crate::{
    c_ffi::{
        boxroot_teardown, caml_sys_get_domain_state, ocaml_interop_runtime_started,
        ocaml_interop_thread_acquire, ocaml_interop_thread_release,
    },
    memory::OCamlRef,
    value::OCaml,
};

extern "C" {
    // Part of OCaml's public C API (`caml/signals.h`) in every OCaml 5
    // release; declared here because `ocaml-sys` does not bind it.
    fn caml_enter_blocking_section_no_pending();
}

/// Releases the runtime lock held by the calling thread without running
/// pending OCaml actions.
///
/// `caml_enter_blocking_section` first runs pending signal handlers, and it
/// propagates an exception raised by one with a non-local jump. Every caller
/// in this module is a Rust frame, usually with live destructors (roots,
/// guards, and the caller's own locals), and jumping over them is undefined
/// behavior. The `_no_pending` variant only releases the lock. A pending
/// signal stays recorded, `caml_leave_blocking_section` re-arms the
/// pending-action check, and the handler runs at the next poll point once
/// control is back in OCaml.
///
/// # Safety
///
/// The calling thread must hold the OCaml runtime lock.
unsafe fn release_runtime_lock() {
    caml_enter_blocking_section_no_pending();
}

/// RAII guard for the OCaml runtime.
///
/// It only owns the runtime's lifetime; it is not an [`OCamlRuntime`] handle.
/// [`OCamlRuntime::init`] releases the runtime lock before returning the
/// guard, so OCaml is reached through [`OCamlRuntime::with_domain_lock`].
///
/// Finish all OCaml calls before dropping the guard. Threads that used only
/// this copy of ocaml-interop may exit later. Join workers that used a separate
/// copy first, since only the copy that started the runtime observes shutdown.
pub struct OCamlRuntimeStartupGuard {
    _not_send_sync: PhantomData<*const ()>,
}

// The guard must never become a way to reach the runtime: `init` releases the
// runtime lock before returning it.
static_assertions::assert_not_impl_any!(OCamlRuntimeStartupGuard: Deref, DerefMut);

/// Per-thread handle to the OCaml runtime.
///
/// The first call to `OCamlRuntime::init()` on the “main” thread
/// will perform `caml_startup` and initialize the runtime. The
/// returned `OCamlRuntimeStartupGuard`, once dropped, will
/// perform the OCaml runtime shutdown and release resources.
///
/// In normal use you don’t pass this handle around yourself—invoke
/// `OCamlRuntime::with_domain_lock(...)` (or use the provided FFI
/// export macros) to enter the OCaml domain and get a `&mut` to it.
pub struct OCamlRuntime {
    _not_send_sync: PhantomData<*const ()>,
}

impl OCamlRuntime {
    /// Initialize the OCaml runtime exactly once.
    ///
    /// Returns a `OCamlRuntimeStartupGuard` that will perform the
    /// OCaml runtime shutdown and release resources once dropped.
    ///
    /// Returns `Err(String)` on a repeated call, when the host program has
    /// already started OCaml, or when startup is disabled by `no-caml-startup`.
    // Keep the caml_startup reference in callers of init. OCaml's bytecode
    // runtime lacks this symbol, even when it links the Rust archive into
    // the executable (for example, in dune utop).
    #[inline]
    pub fn init() -> Result<OCamlRuntimeStartupGuard, String> {
        #[cfg(not(feature = "no-caml-startup"))]
        {
            static INIT_CALLED: AtomicBool = AtomicBool::new(false);

            if INIT_CALLED
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                return Err("OCaml runtime already initialized".to_string());
            }
            // INIT_CALLED only tracks this copy of the crate. The runtime's
            // domain count also sees startup by OCaml or another library.
            if runtime_is_running() {
                return Err("OCaml runtime already started by the host program".to_string());
            }
            unsafe {
                let arg0 = c"ocaml".as_ptr() as *const ocaml_sys::Char;
                let args = [arg0, core::ptr::null()];
                ocaml_sys::caml_startup(args.as_ptr());
                crate::c_ffi::boxroot_setup();
                release_runtime_lock();
            }

            Ok(OCamlRuntimeStartupGuard {
                _not_send_sync: PhantomData,
            })
        }
        #[cfg(feature = "no-caml-startup")]
        return Err(
            "Rust code called from OCaml should not try to initialize the runtime".to_string(),
        );
    }

    /// Release the OCaml runtime lock, call `f`, and re-acquire the OCaml runtime lock.
    ///
    /// Pending OCaml signal handlers are not run when the lock is released,
    /// because an exception raised by one would jump over Rust frames without
    /// running their destructors. They stay pending and run once control is
    /// back in OCaml.
    pub fn releasing_runtime<T, F>(&mut self, f: F) -> T
    where
        F: FnOnce() -> T,
    {
        OCamlBlockingSection::new().perform(f)
    }

    /// Returns the OCaml valued to which this GC tracked reference points to.
    pub fn get<'tmp, T>(&'tmp self, reference: OCamlRef<T>) -> OCaml<'tmp, T> {
        OCaml {
            _marker: PhantomData,
            raw: unsafe { reference.get_raw() },
        }
    }

    /// Run f with the OCaml lock held (enter / leave automatically).
    ///
    /// This is a blocking call that will wait until the OCaml runtime is available.
    ///
    /// # Panics
    ///
    /// Panics if the OCaml runtime is not running: before
    /// [`OCamlRuntime::init`] has started it, or after its
    /// [`OCamlRuntimeStartupGuard`] has shut it down.
    ///
    /// Also panics if the calling thread already holds the runtime lock: inside an
    /// exported function, an [`OCamlExecutor`](crate::OCamlExecutor) job, or
    /// another `with_domain_lock`. Code there already has an
    /// `&mut OCamlRuntime` and must use it. Taking the lock again would wait for
    /// this same thread forever, and handing out a second handle would let an
    /// allocation through it move unrooted [`OCaml`] values that are still
    /// borrowed from the first one.
    pub fn with_domain_lock<F, T>(f: F) -> T
    where
        F: FnOnce(&mut Self) -> T,
    {
        if !runtime_is_running() {
            panic!(
                "OCamlRuntime::with_domain_lock called while the OCaml runtime is not \
                 running; start it with OCamlRuntime::init and keep the returned guard \
                 alive while OCaml is in use"
            );
        }
        if holds_runtime_lock() {
            panic!(
                "OCamlRuntime::with_domain_lock called on a thread that already holds \
                 the OCaml runtime lock; use the OCamlRuntime handle already in scope"
            );
        }
        let mut lock = OCamlDomainLock::new();
        f(&mut lock.runtime)
    }
}

impl Drop for OCamlRuntimeStartupGuard {
    fn drop(&mut self) {
        RUNTIME_SHUT_DOWN.store(true, Ordering::Release);
        // Drain releases that already saw a running runtime. They may need
        // the domain lock, so wait before reacquiring it for caml_shutdown.
        drop(
            THREAD_RELEASES
                .write()
                .unwrap_or_else(PoisonError::into_inner),
        );
        unsafe {
            ocaml_sys::caml_leave_blocking_section();
            // Boxroot is torn down last because shutting the runtime down
            // terminates the main domain, which runs Boxroot's
            // domain-termination hook. That hook reads the domain's Boxroot
            // state through a thread-local cache, which would point at freed
            // memory if Boxroot had already been torn down.
            ocaml_sys::caml_shutdown();
            boxroot_teardown();
        }
    }
}

/// Set when [`OCamlRuntimeStartupGuard`] shuts the OCaml runtime down.
///
/// Only a program that started the runtime with [`OCamlRuntime::init`] has
/// that guard; a program whose main function is OCaml exits instead of
/// shutting the runtime down.
static RUNTIME_SHUT_DOWN: AtomicBool = AtomicBool::new(false);

/// A final thread release can take the domain lock to unregister the
/// thread. The lock is never available again after caml_shutdown. Keep
/// those releases on the running side of shutdown without serializing
/// unrelated threads or holding the shared C setup mutex.
static THREAD_RELEASES: RwLock<()> = RwLock::new(());

/// Whether the OCaml runtime has started and not yet shut down.
///
/// This must be checked before a thread registers with OCaml
/// ([`OCamlThreadRegistrationGuard`]): `caml_c_thread_register`, which
/// `ocaml_interop_thread_acquire` calls, returns 0 both when the runtime is not
/// running and when the thread is already registered, and entering a runtime
/// that is not running dereferences null runtime state.
///
/// Whether the runtime has started comes from the runtime's count of running
/// domains, read by `ocaml_interop_runtime_started`: `caml_startup` starts the
/// main domain, so a count of zero means it has not started. That covers
/// programs whose main function is OCaml as well as [`OCamlRuntime::init`].
/// The count cannot tell that the runtime has shut down, because
/// `caml_shutdown` leaves the last domain counted (`caml_domain_terminate` in
/// runtime/domain.c), so shutdown is tracked by [`RUNTIME_SHUT_DOWN`].
fn runtime_is_running() -> bool {
    // SAFETY: the helper takes no arguments, only loads the runtime's counter
    // atomically, and may be called from any thread, before the runtime has
    // started and without the runtime lock.
    let started = unsafe { ocaml_interop_runtime_started() } != 0;
    started && !RUNTIME_SHUT_DOWN.load(Ordering::Acquire)
}

/// Whether the calling thread holds its OCaml domain's runtime lock.
///
/// OCaml 5 sets the thread-local `Caml_state` when a thread acquires its
/// domain lock and clears it when the thread releases it
/// (`caml_acquire_domain_lock` and `caml_release_domain_lock` in
/// runtime/domain.c). Both the runtime's own blocking sections and systhreads'
/// go through those two functions, so a non-null `Caml_state` means the lock
/// is held. Threads that never registered with OCaml see null.
///
/// `caml_sys_get_domain_state` must return the nullable state
/// (`Caml_state_opt`) for this check; see c/lib/ocaml_sys_helpers.c.
fn holds_runtime_lock() -> bool {
    unsafe { !caml_sys_get_domain_state().is_null() }
}

struct OCamlBlockingSection;

impl OCamlBlockingSection {
    fn new() -> Self {
        Self
    }

    fn perform<T, F>(self, f: F) -> T
    where
        F: FnOnce() -> T,
    {
        unsafe { release_runtime_lock() };
        f()
    }
}

impl Drop for OCamlBlockingSection {
    fn drop(&mut self) {
        unsafe { ocaml_sys::caml_leave_blocking_section() };
    }
}

/// In OCaml 5 each **domain** has its own minor-heap and GC state.  Entering
/// OCaml from C requires the thread to *leave* the “blocking section”, thereby
/// resuming normal allocation/GC activity for **this domain**.  This guard
/// performs that transition in `new()` and restores the blocking section in
/// `Drop`.
///
/// The guard owns its handle. During `releasing_runtime`, this thread can
/// enter OCaml again while the outer handle is mutably borrowed. The inner
/// guard needs a separate handle to keep the mutable borrows disjoint.
struct OCamlDomainLock {
    runtime: OCamlRuntime,
}

impl OCamlDomainLock {
    #[inline(always)]
    fn new() -> Self {
        OCamlThreadRegistrationGuard::ensure();
        unsafe {
            ocaml_sys::caml_leave_blocking_section();
            Self {
                runtime: internal::local_runtime_handle(),
            }
        }
    }
}

impl Drop for OCamlDomainLock {
    fn drop(&mut self) {
        unsafe {
            release_runtime_lock();
        };
    }
}

// Thread registration handling

/// RAII guard for this copy of ocaml-interop's registration of a thread with
/// the OCaml runtime.
///
/// One guard is created per thread, in the `thread_local!`
/// [`OCAML_THREAD_REGISTRATION_GUARD`], the first time the thread enters
/// OCaml through [`OCamlDomainLock`], and dropped by the thread's thread-local
/// destructors when it exits. It holds one acquire of the thread in the
/// registration count that `c/lib/ocaml_interop_threads.c` keeps for the
/// whole program: creating it calls `ocaml_interop_thread_acquire`, and
/// dropping it calls `ocaml_interop_thread_release` unless this copy has
/// begun shutting down the runtime. In that case the registration dies
/// with the runtime and its per-thread storage with the thread.
///
/// A program may link several Rust libraries, each with its own hidden copy
/// of this crate and so its own guard on the same thread, but only one copy
/// of that C. The C registers the thread on its first acquire, from any copy,
/// and unregisters it on its last release, and only if it registered it. So
/// the thread stays registered until every copy's guard has been dropped,
/// whatever order their thread-local destructors run in, and threads that
/// OCaml created are never unregistered. Calling `caml_c_thread_register` and
/// `caml_c_thread_unregister` directly, as this guard used to, let the first
/// copy to drop its guard detach a thread that another copy still used.
///
/// The guard is only created after [`OCamlRuntime::with_domain_lock`] has
/// checked that the runtime is running and that the thread does not hold the
/// runtime lock, which the C requires. It is dropped at thread exit, when the
/// thread no longer holds the lock.
///
/// Thread-local destructors must not call into OCaml: this guard may already
/// have been dropped, and then entering OCaml through this copy panics.
/// Dropping a [`BoxRoot`](crate::BoxRoot) there is fine, because releasing a
/// root needs neither the runtime lock nor a registered thread.
struct OCamlThreadRegistrationGuard {
    _not_send_sync: PhantomData<*const ()>,
}

thread_local! {
    /// This thread's [`OCamlThreadRegistrationGuard`], created by
    /// [`OCamlThreadRegistrationGuard::ensure`].
    static OCAML_THREAD_REGISTRATION_GUARD: OCamlThreadRegistrationGuard = {
        // SAFETY: only reached from `ensure`, whose callers have checked that
        // the runtime is running and that this thread does not hold the
        // runtime lock. The matching release is in `Drop`, on this thread.
        unsafe { ocaml_interop_thread_acquire() };
        OCamlThreadRegistrationGuard {
            _not_send_sync: PhantomData,
        }
    };
}

impl OCamlThreadRegistrationGuard {
    /// Makes sure this copy has acquired the calling thread's registration
    /// with OCaml. **Call it before any code that may touch the OCaml
    /// runtime from a thread that does not hold the runtime lock.**
    ///
    /// The first call on a thread creates the guard; later calls are a
    /// thread-local lookup. Panics if called from a thread-local destructor
    /// after the guard has been dropped.
    #[inline(always)]
    pub fn ensure() {
        OCAML_THREAD_REGISTRATION_GUARD.with(|_| {});
    }
}

impl Drop for OCamlThreadRegistrationGuard {
    fn drop(&mut self) {
        // A thread exiting inside OCaml already holds the domain lock.
        // The C only updates its count in that case. Waiting for a writer
        // here could block a different thread trying to unregister.
        let _release = (!holds_runtime_lock()).then(|| {
            THREAD_RELEASES
                .read()
                .unwrap_or_else(PoisonError::into_inner)
        });
        if RUNTIME_SHUT_DOWN.load(Ordering::Acquire) {
            return;
        }
        // SAFETY: the guard holds exactly one acquire, taken on this thread
        // (thread-locals are dropped on their own thread), and the thread
        // does not hold the runtime lock at exit. If it does, because it is
        // ending the process from inside OCaml, the C leaves it registered
        // instead of waiting for that lock.
        unsafe { ocaml_interop_thread_release() };
    }
}

// For initializing from an OCaml-driven program

#[no_mangle]
extern "C" fn ocaml_interop_setup(_unit: crate::RawOCaml) -> crate::RawOCaml {
    ocaml_sys::UNIT
}

#[no_mangle]
extern "C" fn ocaml_interop_teardown(_unit: crate::RawOCaml) -> crate::RawOCaml {
    unsafe { boxroot_teardown() };
    ocaml_sys::UNIT
}

#[doc(hidden)]
pub mod internal {
    use super::OCamlRuntime;
    use crate::c_ffi::{ocaml_interop_registered_thread_count, ocaml_interop_thread_acquire_count};
    use core::{
        marker::PhantomData,
        ops::{Deref, DerefMut},
    };
    use std::ffi::c_int;

    /// How many acquires of the calling thread's OCaml registration have not
    /// been released yet, counted for every copy of ocaml-interop in the
    /// program. Each copy holds one from the thread's first entry into OCaml
    /// through it until the thread exits. For tests and diagnostics; safe to
    /// call from any thread, with or without the runtime lock.
    pub fn thread_acquire_count() -> c_int {
        // SAFETY: only reads the calling thread's own state.
        unsafe { ocaml_interop_thread_acquire_count() }
    }

    /// How many threads ocaml-interop has registered with OCaml and not yet
    /// unregistered, in the whole program. Threads that OCaml created are not
    /// counted. For tests and diagnostics; safe to call from any thread, with
    /// or without the runtime lock (it briefly takes the C's setup mutex, which
    /// is never held while waiting for the runtime lock). Workers that exit
    /// after shutdown stay in the count because they cannot unregister.
    pub fn registered_thread_count() -> c_int {
        // SAFETY: only reads a counter under the C's own mutex.
        unsafe { ocaml_interop_registered_thread_count() }
    }

    /// Creates a handle for a single entry into OCaml.
    ///
    /// # Safety
    ///
    /// The calling thread must hold the domain lock whenever the handle is in
    /// use. Suspend all use of any outer handle until this entry returns.
    #[inline(always)]
    pub(crate) unsafe fn local_runtime_handle() -> OCamlRuntime {
        OCamlRuntime {
            _not_send_sync: PhantomData,
        }
    }

    /// The runtime handle of a function exported with `#[ocaml_interop::export]`.
    ///
    /// The generated code creates one as a local temporary and borrows the
    /// function's `&mut OCamlRuntime` (or `&OCamlRuntime`) from it. That ties
    /// the handle, and every unrooted `OCaml` argument borrowed from it, to the
    /// call: neither can be stored past it, where a later GC could have moved
    /// the value. Each reentrant callback also owns a separate handle.
    pub struct ExportRuntime {
        runtime: OCamlRuntime,
    }

    impl ExportRuntime {
        /// Returns the handle of the calling thread's OCaml runtime.
        ///
        /// With the `without-ocamlopt` feature, it first panics if this copy
        /// of ocaml-interop has not passed its version check, so that every
        /// exported function refuses to run until it has (see
        /// [`crate::abi`]).
        ///
        /// # Safety
        ///
        /// The calling thread must hold the OCaml runtime lock for as long as
        /// the handle is used, as OCaml does while it runs an exported function.
        #[inline(always)]
        pub unsafe fn recover() -> Self {
            crate::abi::assert_version_checked();
            ExportRuntime {
                runtime: local_runtime_handle(),
            }
        }
    }

    impl Deref for ExportRuntime {
        type Target = OCamlRuntime;

        fn deref(&self) -> &OCamlRuntime {
            &self.runtime
        }
    }

    impl DerefMut for ExportRuntime {
        fn deref_mut(&mut self) -> &mut OCamlRuntime {
            &mut self.runtime
        }
    }
}
