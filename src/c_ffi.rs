//! Declarations of the C in `c/lib` that this crate calls: Boxroot, and this
//! repository's own helpers (`c/lib/ocaml_interop.h`).
//!
//! The declarations in `c_ffi/generated.rs` come from those headers, through
//! `c/generate-bindings.sh`, and CI fails when the committed file differs
//! from the script's output. C is linked by symbol name only, so a
//! hand-written declaration that disagreed with the C would still link, and
//! would corrupt memory at run time instead. Call these functions through
//! this module rather than declaring them again; see `c/README.md`.
//!
//! The script leaves out the OCaml types that the declarations use, and this
//! module defines them, so that the generated file is the same whichever
//! OCaml version and platform generated it.

#![allow(non_camel_case_types)]

/// OCaml's `value`.
///
/// OCaml defines it as `intnat`, an integer the size of a pointer, spelled
/// `long` on Linux and macOS but `long long` on 64-bit Windows. `isize` is
/// that integer on every platform, and is the type that `ocaml-sys` and
/// [`RawOCaml`](crate::RawOCaml) use.
pub type value = isize;

/// OCaml's per-domain runtime state, `caml_domain_state`, left opaque.
///
/// Its fields differ between OCaml versions, and this crate only compares a
/// pointer to it with null, so no field is declared. The zero-sized private
/// field keeps it from being constructed outside this module.
#[repr(C)]
pub struct caml_domain_state {
    _private: [u8; 0],
}

// bindgen emits every constant of an enum when one of them is allowlisted,
// and this crate only uses some of them.
#[allow(dead_code)]
mod generated;

pub use generated::*;

// In a default build, the `ocaml-boxroot-sys` build script compiles Boxroot's
// C and asks for it to be linked. This crate no longer calls that crate's
// declarations, and Rust links the native libraries only of the crates that
// the code refers to, so this reference keeps Boxroot's C in the link.
use ocaml_boxroot_sys as _;
