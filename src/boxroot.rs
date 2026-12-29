// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

use std::{marker::PhantomData, ops::Deref, ptr::NonNull};

use crate::{
    c_ffi::{
        boxroot, boxroot_create, boxroot_delete, boxroot_error_string, boxroot_modify,
        boxroot_status, boxroot_status_code, bxr_private, value, BOXROOT_RUNNING,
        BOXROOT_TORE_DOWN,
    },
    memory::OCamlCell,
    OCaml, OCamlRef, OCamlRuntime,
};

/// `BoxRoot<T>` is a container for a rooted [`OCaml`]`<T>` value.
///
/// [`BoxRoot::new`] and [`BoxRoot::keep`] panic if the calling thread does
/// not hold the domain lock, even for immediate values such as [`OCaml::of_i32`].
/// Dropping a root does not require the lock.
pub struct BoxRoot<T: 'static> {
    /// The root that Boxroot allocated, which this value owns and deletes on
    /// drop. Never null: a null result from `boxroot_create` panics instead.
    boxroot: NonNull<bxr_private>,
    _marker: PhantomData<T>,
}

fn boxroot_fail() -> ! {
    let reason = unsafe { std::ffi::CStr::from_ptr(boxroot_error_string()) }.to_string_lossy();
    panic!("Failed to allocate boxroot, boxroot_error_string() -> {reason}");
}

/// Whether Boxroot is set up and not yet torn down.
fn boxroot_running() -> bool {
    boxroot_status_is(BOXROOT_RUNNING)
}

/// Whether Boxroot has been torn down, which is final for the process: by
/// `Ocaml_interop_c.teardown` (c/lib/ocaml_interop_teardown.c) in a program
/// whose main function is OCaml, or when an [`OCamlRuntimeStartupGuard`]
/// shuts the runtime down.
///
/// [`OCamlRuntimeStartupGuard`]: crate::OCamlRuntimeStartupGuard
fn boxroot_torn_down() -> bool {
    boxroot_status_is(BOXROOT_TORE_DOWN)
}

/// Whether Boxroot's status is `code`.
///
/// `boxroot_status` returns one of Boxroot's status codes as an `int`, while
/// bindgen gives the codes their enum's unsigned type, so the status is
/// converted before comparing. A negative status is not a code, and so not
/// `code`.
fn boxroot_status_is(code: boxroot_status_code) -> bool {
    // SAFETY: boxroot_status only loads Boxroot's status atomically, and may
    // be called at any time, from any thread.
    let status = unsafe { boxroot_status() };
    boxroot_status_code::try_from(status) == Ok(code)
}

impl<T> BoxRoot<T> {
    /// Creates a new root from an [`OCaml`]`<T>` value.
    ///
    /// # Panics
    ///
    /// Panics if Boxroot cannot allocate the root, or if Boxroot has been
    /// torn down. After a teardown, Boxroot's inline allocation path would
    /// take a slot from a freed pool on a thread that had used Boxroot
    /// before, so the status is checked first.
    pub fn new(val: OCaml<T>) -> BoxRoot<T> {
        if boxroot_torn_down() {
            panic!(
                "BoxRoot::new called after Boxroot was torn down (by \
                 Ocaml_interop_c.teardown, or by dropping the \
                 OCamlRuntimeStartupGuard); no root can be created after that"
            );
        }
        if let Some(boxroot) = NonNull::new(unsafe { boxroot_create(val.raw) }) {
            BoxRoot {
                boxroot,
                _marker: PhantomData,
            }
        } else {
            boxroot_fail();
        }
    }

    /// The cell that holds the rooted value, which Boxroot updates when the
    /// GC moves the value.
    ///
    /// This is what boxroot.h's inline `boxroot_get_ref` returns: a root is a
    /// pointer to its cell (`return (value *)r;`). Reading the cell here
    /// rather than calling the C, as `ocaml-boxroot-sys` also does, avoids a
    /// call for every read of a root, which is why `c/generate-bindings.sh`
    /// does not declare `boxroot_get` or `boxroot_get_ref`.
    ///
    /// The pointer is valid until the root is modified or deleted, and the
    /// cell may only be read while holding the domain lock.
    fn cell(&self) -> *const value {
        self.boxroot.as_ptr().cast_const().cast::<value>()
    }

    /// Gets the value stored in this root as an [`OCaml`]`<T>`.
    pub fn get<'a>(&self, cr: &'a OCamlRuntime) -> OCaml<'a, T> {
        // SAFETY: `cr` shows that this thread holds the domain lock, and the
        // root is live, so its cell holds a valid value.
        unsafe { OCaml::new(cr, *self.cell()) }
    }

    /// Roots the OCaml value `val`, returning an [`OCamlRef`]`<T>`.
    ///
    /// # Panics
    ///
    /// As with [`BoxRoot::new`], the calling thread must hold the domain lock
    /// and allocating a replacement root must succeed.
    pub fn keep<'tmp>(&'tmp mut self, val: OCaml<T>) -> OCamlRef<'tmp, T> {
        // `boxroot_modify` may move the value to a new root, and updates the
        // root through this pointer. `NonNull<bxr_private>` has the layout of
        // the C `boxroot` pointer, and the C never stores null there.
        let root = std::ptr::from_mut(&mut self.boxroot).cast::<boxroot>();
        unsafe {
            if !boxroot_modify(root, val.raw) {
                boxroot_fail();
            }
            &*(self.cell().cast::<OCamlCell<T>>())
        }
    }
}

impl<T> Drop for BoxRoot<T> {
    fn drop(&mut self) {
        // Tearing Boxroot down frees every pool, including the slot this root
        // occupies, so a root that outlives the teardown has nothing left to
        // release. Deleting it would write into freed memory.
        if boxroot_running() {
            unsafe { boxroot_delete(self.boxroot.as_ptr()) }
        }
    }
}

impl<T> Deref for BoxRoot<T> {
    type Target = OCamlCell<T>;

    fn deref(&self) -> OCamlRef<'_, T> {
        unsafe { &*(self.cell().cast::<OCamlCell<T>>()) }
    }
}

#[cfg(test)]
mod boxroot_assertions {
    use super::*;
    use static_assertions::assert_not_impl_any;

    // Assert that BoxRoot<T> does not implement Send or Sync for some concrete T.
    // Using a simple type like () or i32 is sufficient.
    assert_not_impl_any!(BoxRoot<()>: Send, Sync);
    assert_not_impl_any!(BoxRoot<i32>: Send, Sync);
}
