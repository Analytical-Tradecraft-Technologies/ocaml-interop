// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

use ocaml_boxroot_sys::boxroot_teardown;
use std::{
    cell::UnsafeCell,
    ffi::c_int,
    marker::PhantomData,
    ops::{Deref, DerefMut},
    sync::atomic::{AtomicBool, Ordering},
};

use crate::{memory::OCamlRef, value::OCaml};

extern "C" {
    // Part of OCaml's public C API (`caml/signals.h`) in every OCaml 5
    // release; declared here because `ocaml-sys` does not bind it.
    fn caml_enter_blocking_section_no_pending();

    // Defined in c/lib/ocaml_interop_runtime.c, which reads a runtime
    // internal and so is compiled for the OCaml version that links the
    // program: by this crate's build script, or with `without-ocamlopt` by the
    // `ocaml_interop_c` dune library. Nonzero once the runtime has started.
    fn ocaml_interop_runtime_started() -> std::os::raw::c_int;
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

thread_local! {
  static TLS_RUNTIME: UnsafeCell<OCamlRuntime> = const { UnsafeCell::new({
      OCamlRuntime { _not_send_sync: PhantomData }
  })};
}

/// RAII guard for the OCaml runtime.
///
/// It only owns the runtime's lifetime; it is not an [`OCamlRuntime`] handle.
/// [`OCamlRuntime::init`] releases the runtime lock before returning the
/// guard, so OCaml is reached through [`OCamlRuntime::with_domain_lock`].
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
    /// Returns `Err(String)` if called more than once.
    pub fn init() -> Result<OCamlRuntimeStartupGuard, String> {
        #[cfg(not(feature = "no-caml-startup"))]
        {
            use std::sync::atomic::{AtomicBool, Ordering};

            static INIT_CALLED: AtomicBool = AtomicBool::new(false);

            if INIT_CALLED
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                return Err("OCaml runtime already initialized".to_string());
            }
            unsafe {
                let arg0 = c"ocaml".as_ptr() as *const ocaml_sys::Char;
                let args = [arg0, core::ptr::null()];
                ocaml_sys::caml_startup(args.as_ptr());
                ocaml_boxroot_sys::boxroot_setup();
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
        f(&mut lock)
    }
}

impl Drop for OCamlRuntimeStartupGuard {
    fn drop(&mut self) {
        RUNTIME_SHUT_DOWN.store(true, Ordering::Release);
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

/// Whether the OCaml runtime has started and not yet shut down.
///
/// This must be checked before a thread registers with OCaml:
/// `caml_c_thread_register` returns 0 both when the runtime is not running and
/// when the thread is already registered, and entering a runtime that is not
/// running dereferences null runtime state.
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
    unsafe { !ocaml_sys::caml_sys_get_domain_state().is_null() }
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
/// While the guard is alive the current OS thread is the **only** thread that
/// can run OCaml code *inside this domain*.  That exclusivity makes it sound
/// to hand out **one** mutable reference to the process-wide
/// [`OCamlRuntime`] but only for the guard’s lifetime.
///
/// # Safety invariant
///
/// *Each* live `OCamlDomainLock` owns the “entered” state of the current
/// domain.  Creating a second guard simultaneously (nesting) would yield two
/// overlapping `&mut OCamlRuntime` borrows (that is undefined behaviour in
/// Rust) and would also violate the enter/leave protocol required by the OCaml
/// C API.  Likewise, leaking a guard with `mem::forget` keeps the domain
/// permanently *entered* and the mutable reference alive beyond its intended
/// scope; both are unsound.
///
/// Consequently this type is **!Send + !Sync** and must remain on the thread
/// where it was constructed.
struct OCamlDomainLock {
    _not_send_sync: PhantomData<*const ()>,
}

impl OCamlDomainLock {
    #[inline(always)]
    fn new() -> Self {
        OCamlThreadRegistrationGuard::ensure();
        unsafe {
            ocaml_sys::caml_leave_blocking_section();
        };
        Self {
            _not_send_sync: PhantomData,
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

impl Deref for OCamlDomainLock {
    type Target = OCamlRuntime;

    fn deref(&self) -> &OCamlRuntime {
        unsafe { internal::recover_runtime_handle() }
    }
}

impl DerefMut for OCamlDomainLock {
    fn deref_mut(&mut self) -> &mut OCamlRuntime {
        unsafe { internal::recover_runtime_handle_mut() }
    }
}

// Thread registration handling

// These mirror the declarations in OCaml's `caml/threads.h`, which return a C
// `int`: 1 when the call registered or detached the thread, 0 otherwise. The
// return type must stay `c_int`. Reading the 32-bit result as a wider integer
// reads bits the C side never set.
extern "C" {
    pub fn caml_c_thread_register() -> c_int;
    pub fn caml_c_thread_unregister() -> c_int;
}

/// RAII guard for per-thread OCaml runtime registration.
///
/// This struct is instantiated once per thread (via the `thread_local!`
/// `OCAML_THREAD`) to ensure that the OCaml runtime is registered
/// before any FFI calls into OCaml. The `registered` field is set to `true`
/// **only** if the initial call to `caml_c_thread_register()` returns `1`
/// (indicating success). When the thread exits, the guard’s `Drop`
/// implementation will call `caml_c_thread_unregister()` exactly once
/// if and only if `registered` is `true`.
struct OCamlThreadRegistrationGuard {
    registered: bool,
}

thread_local! {
    static OCAML_THREAD_REGISTRATION_GUARD: OCamlThreadRegistrationGuard = {
        let ok = unsafe { caml_c_thread_register() } == 1;
        OCamlThreadRegistrationGuard { registered: ok }
    };
}

impl OCamlThreadRegistrationGuard {
    /// **Call this at the start of any function that may touch the OCaml runtime.**
    ///
    /// After the first invocation in the thread it’s just a cheap TLS lookup.
    #[inline(always)]
    pub fn ensure() {
        OCAML_THREAD_REGISTRATION_GUARD.with(|_| {});
    }
}

impl Drop for OCamlThreadRegistrationGuard {
    fn drop(&mut self) {
        if self.registered {
            unsafe {
                caml_c_thread_unregister();
            }
        }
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
    use super::{OCamlRuntime, TLS_RUNTIME};
    use core::{
        marker::PhantomData,
        ops::{Deref, DerefMut},
    };

    /// The runtime handle of a function exported with `#[ocaml_interop::export]`.
    ///
    /// The generated code creates one as a local temporary and borrows the
    /// function's `&mut OCamlRuntime` (or `&OCamlRuntime`) from it. That ties
    /// the handle, and every unrooted `OCaml` argument borrowed from it, to the
    /// call: neither can be stored past it, where a later GC could have moved
    /// the value. [`recover_runtime_handle_mut`] would hand out a `'static`
    /// reference instead.
    ///
    /// It is `!Send` because the runtime handle belongs to the calling thread.
    pub struct ExportRuntime {
        _not_send_sync: PhantomData<*const ()>,
    }

    impl ExportRuntime {
        /// Returns the handle of the calling thread's OCaml runtime.
        ///
        /// # Safety
        ///
        /// The calling thread must hold the OCaml runtime lock for as long as
        /// the handle is used, as OCaml does while it runs an exported function.
        #[inline(always)]
        pub unsafe fn recover() -> Self {
            ExportRuntime {
                _not_send_sync: PhantomData,
            }
        }
    }

    impl Deref for ExportRuntime {
        type Target = OCamlRuntime;

        fn deref(&self) -> &OCamlRuntime {
            // SAFETY: `recover`'s caller guarantees that this thread holds the
            // runtime lock while the handle exists.
            unsafe { recover_runtime_handle() }
        }
    }

    impl DerefMut for ExportRuntime {
        fn deref_mut(&mut self) -> &mut OCamlRuntime {
            // SAFETY: as in `deref`. The `&mut self` borrow keeps this the only
            // mutable reference handed out through this handle.
            unsafe { recover_runtime_handle_mut() }
        }
    }

    #[inline(always)]
    pub unsafe fn recover_runtime_handle_mut() -> &'static mut OCamlRuntime {
        TLS_RUNTIME.with(|cell| &mut *cell.get())
    }

    #[inline(always)]
    pub unsafe fn recover_runtime_handle() -> &'static OCamlRuntime {
        TLS_RUNTIME.with(|cell| &*cell.get())
    }
}
