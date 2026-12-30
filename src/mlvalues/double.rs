//! Reads and writes of the unboxed `float`s stored inside OCaml blocks.
//!
//! OCaml keeps a `float` unboxed in three places: the payload of a boxed
//! `float` (a `Double_tag` block), the elements of a `floatarray`, and the
//! fields of a record whose fields are all `float`s (both `Double_array_tag`
//! blocks). `<caml/mlvalues.h>` reads and writes them with the `Double_val`,
//! `Store_double_val`, `Double_flat_field` and `Store_double_flat_field`
//! macros. Rust cannot expand C macros, so `ocaml-sys` declares C functions
//! that wrap them, and that C must then be compiled against the headers of
//! the OCaml version doing the final link. This module does the same work in
//! Rust instead.
//!
//! In OCaml 5.2 to 5.5 those macros are plain `double` loads and stores at the
//! block's address unless `ARCH_ALIGN_DOUBLE` is defined, and OCaml's
//! `configure` defines it only for 32-bit targets. On a 64-bit target a
//! `double` takes exactly one word (`Double_wosize` is 1), so flat field `i`
//! starts at word `i` of the block. The `volatile` in `Double_flat_field` only
//! qualifies the pointer arithmetic: the macro casts the result back to a
//! `value` before `Double_val` loads it, so the load itself is a plain one, as
//! it is here. The assertions below stop the crate from building on a target
//! where this layout would not hold.

use super::RawOCaml;
use core::mem::{align_of, size_of};

// One `f64` fills exactly one OCaml word, so flat field `i` is word `i`.
const _: () = assert!(size_of::<f64>() == size_of::<RawOCaml>());
// OCaml aligns every block, and so every word in it, to a word boundary,
// which is then also enough for an `f64`.
const _: () = assert!(align_of::<f64>() <= align_of::<RawOCaml>());

/// Returns the address of the unboxed `f64` at flat field `index` of `block`.
///
/// # Safety
///
/// `block` must be an OCaml block (a pointer to its first field, as OCaml
/// values are) with more than `index` words.
unsafe fn flat_field_ptr(block: RawOCaml, index: usize) -> *mut f64 {
    ocaml_sys::field(block, index).cast::<f64>()
}

/// Returns the `f64` in a boxed OCaml `float`, like `Double_val`.
///
/// # Safety
///
/// `v` must be a live OCaml `float` (a `Double_tag` block), and the current
/// thread must hold the OCaml runtime lock so the GC cannot move it.
pub(crate) unsafe fn double_val(v: RawOCaml) -> f64 {
    flat_field_ptr(v, 0).read()
}

/// Returns the unboxed `f64` at `index` of a `Double_array_tag` block, such
/// as a `floatarray` or a record whose fields are all `float`s, like
/// `Double_flat_field`.
///
/// # Safety
///
/// `block` must be a live `Double_array_tag` block with more than `index`
/// fields, and the current thread must hold the OCaml runtime lock.
pub(crate) unsafe fn double_flat_field(block: RawOCaml, index: usize) -> f64 {
    flat_field_ptr(block, index).read()
}

/// Copies a nonempty OCaml `floatarray` into Rust-owned storage.
///
/// # Safety
///
/// `len` must be positive and `block` must be a live `Double_array_tag` block
/// with `len` initialized fields. The caller must hold the runtime lock throughout
/// the copy.
pub(crate) unsafe fn copy_double_array(block: RawOCaml, len: usize) -> Vec<f64> {
    let mut values = Vec::with_capacity(len);
    // Each OCaml word is one aligned double. The fresh allocation is disjoint
    // from the OCaml heap and the copy initializes all len elements.
    core::ptr::copy_nonoverlapping(flat_field_ptr(block, 0), values.as_mut_ptr(), len);
    values.set_len(len);
    values
}

/// Stores `value` unboxed at `index` of a `Double_array_tag` block, like
/// `Store_double_flat_field`. The fields hold no OCaml values, so no write
/// barrier is needed.
///
/// # Safety
///
/// `block` must be a live `Double_array_tag` block with more than `index`
/// fields, and the current thread must hold the OCaml runtime lock.
pub(crate) unsafe fn store_double_flat_field(block: RawOCaml, index: usize, value: f64) {
    flat_field_ptr(block, index).write(value);
}

#[cfg(test)]
mod tests;
