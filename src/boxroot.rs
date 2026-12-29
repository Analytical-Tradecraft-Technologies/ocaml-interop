// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

use std::{marker::PhantomData, ops::Deref, ptr::NonNull};

use crate::{
    c_ffi::{
        boxroot, boxroot_create, boxroot_delete, boxroot_error_string, boxroot_modify,
        boxroot_status, boxroot_status_code, bxr_private, BOXROOT_RUNNING,
    },
    memory::OCamlCell,
    mlvalues::{is_long, RawOCaml},
    OCaml, OCamlRef, OCamlRuntime,
};

/// `BoxRoot<T>` is a container for a rooted [`OCaml`]`<T>` value.
///
/// Immediate values such as integers stay inline and need no domain lock.
/// Creating or updating a root for a heap value requires the domain lock.
/// Dropping a root does not require the lock.
pub struct BoxRoot<T: 'static> {
    slot: Slot,
    _marker: PhantomData<T>,
}

enum Slot {
    Immediate(RawOCaml),
    Rooted(NonNull<bxr_private>),
}

impl Slot {
    fn new(raw: RawOCaml) -> Self {
        if is_long(raw) {
            return Self::Immediate(raw);
        }
        match NonNull::new(unsafe { boxroot_create(raw) }) {
            Some(boxroot) => Self::Rooted(boxroot),
            None => boxroot_fail(),
        }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Self::Rooted(boxroot) = self {
            // Teardown frees all pools. A root that outlives the runtime
            // must not write into the freed slot.
            if boxroot_running() {
                unsafe { boxroot_delete(boxroot.as_ptr()) }
            }
        }
    }
}

fn boxroot_fail() -> ! {
    let reason = unsafe { std::ffi::CStr::from_ptr(boxroot_error_string()) }.to_string_lossy();
    panic!("Failed to allocate boxroot, boxroot_error_string() -> {reason}");
}

/// Whether Boxroot is set up and not yet torn down.
///
/// `boxroot_status` returns one of Boxroot's status codes as an `int`, while
/// bindgen gives the codes their enum's unsigned type, so the status is
/// converted before comparing. A negative status is not a code, and so not
/// `BOXROOT_RUNNING`.
fn boxroot_running() -> bool {
    // SAFETY: boxroot_status only loads Boxroot's status atomically, and may
    // be called at any time, from any thread.
    let status = unsafe { boxroot_status() };
    boxroot_status_code::try_from(status) == Ok(BOXROOT_RUNNING)
}

impl<T> BoxRoot<T> {
    /// Creates a new root from an [`OCaml`]`<T>` value.
    ///
    /// # Panics
    ///
    /// Panics if Boxroot cannot allocate a root for a heap value.
    pub fn new(val: OCaml<T>) -> BoxRoot<T> {
        BoxRoot {
            slot: Slot::new(val.raw),
            _marker: PhantomData,
        }
    }

    /// Gets the value stored in this root as an [`OCaml`]`<T>`.
    pub fn get<'a>(&self, cr: &'a OCamlRuntime) -> OCaml<'a, T> {
        cr.get(self)
    }

    /// Roots the OCaml value `val`, returning an [`OCamlRef`]`<T>`.
    ///
    /// # Panics
    ///
    /// Panics if Boxroot cannot allocate or update a root for a heap value.
    pub fn keep<'tmp>(&'tmp mut self, val: OCaml<T>) -> OCamlRef<'tmp, T> {
        match &mut self.slot {
            Slot::Rooted(boxroot) if !is_long(val.raw) => {
                // When Boxroot relocates a slot it updates the non-null
                // pointer in place. NonNull has the C pointer's layout.
                let root = std::ptr::from_mut(boxroot).cast::<boxroot>();
                if !unsafe { boxroot_modify(root, val.raw) } {
                    boxroot_fail();
                }
            }
            slot => *slot = Slot::new(val.raw),
        }
        self
    }
}

impl<T> Deref for BoxRoot<T> {
    type Target = OCamlCell<T>;

    fn deref(&self) -> OCamlRef<'_, T> {
        let raw = match &self.slot {
            Slot::Immediate(raw) => raw,
            // As in boxroot.h's inline boxroot_get_ref, a root points to
            // the cell that the GC updates when it moves the value.
            Slot::Rooted(boxroot) => boxroot.as_ptr().cast_const().cast::<RawOCaml>(),
        };
        // SAFETY: Both cells stay valid until this borrow ends. Reading
        // the value of a heap root still requires the domain lock.
        unsafe { OCamlCell::create_ref(raw) }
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
