use core::marker::PhantomData;

/// Bigarray kind
///
/// # Safety
///
/// This is unsafe to implement, because it allows casts
/// to the implementing type (through `OCaml<Array1<T>>::as_slice()`).
///
/// To make this safe, the type implementing this trait must be
/// safe to transmute from OCaml data with the relevant KIND.
//
// Using a trait for this means a Rust type can only be matched to a
// single kind.  There are enough Rust types that this isn't a problem
// in practice.
pub unsafe trait BigarrayElt: Copy {
    /// OCaml bigarray type identifier
    const KIND: i32;
}

/// Implements [`BigarrayElt`] for `$t` with OCaml kind `$k`, whose elements
/// are `$size` bytes in OCaml (`caml_ba_element_size` in `bigarray.c`).
///
/// The size check fails the build if `$t` has a different size, because
/// conversions copy and borrow `len * size_of::<$t>()` bytes of a bigarray
/// that OCaml allocated as `len * $size`.
macro_rules! make_kind {
    ($k:ident) => {
        // ocaml-sys exposes these flags as fieldless enum variants. Share the
        // integer discriminants between the FFI and the binding generator.
        pub(crate) const $k: i32 = ocaml_sys::bigarray::Kind::$k as i32;
    };
    ($t:ty, $k:ident, $size:expr) => {
        make_kind!($k);
        unsafe impl BigarrayElt for $t {
            const KIND: i32 = $k;
        }
        const _: () = assert!(core::mem::size_of::<$t>() == $size);
    };
}

// In kind order
// The single-argument form describes custom BigarrayElt implementations
// without defining a default Rust element type. In particular, a 4-byte
// Rust `char` cannot represent OCaml's 1-byte Bigarray.char elements.
make_kind!(f32, FLOAT32, 4);
make_kind!(f64, FLOAT64, 8);
make_kind!(i8, SINT8, 1);
make_kind!(u8, UINT8, 1);
make_kind!(i16, SINT16, 2);
make_kind!(u16, UINT16, 2);
make_kind!(i32, INT32, 4);
make_kind!(i64, INT64, 8);
make_kind!(CAML_INT);
make_kind!(isize, NATIVE_INT, core::mem::size_of::<ocaml_sys::Intnat>());
make_kind!(COMPLEX32);
make_kind!(COMPLEX64);
make_kind!(CHAR);

pub struct Array1<A: BigarrayElt> {
    _marker: PhantomData<A>,
}
