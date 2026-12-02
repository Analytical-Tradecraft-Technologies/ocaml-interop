// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

// Check that OCaml<T> values are not accessible after an allocation.
// Must fail with:
// error[E0499]: cannot borrow `*cr` as mutable more than once at a time
/// ```compile_fail
/// # use ocaml_interop::*;
/// # let _guard = &mut OCamlRuntime::init().unwrap();
/// # let cr = internal::recover_runtime_handle_mut();
/// let arg1: OCaml<String> = "test".to_owned().to_ocaml(cr);
/// let arg2: OCaml<String> = "test".to_owned().to_ocaml(cr);
/// let arg1_rust: String = arg1.to_rust();
/// # ()
/// ```
pub struct LivenessFailureCheck;

// Checks that OCamlRef values made from non-immediate OCaml values cannot be used
// as if they were references to rooted values.
// Must fail with:
// error[E0499]: cannot borrow `*cr` as mutable more than once at a time
/// ```compile_fail
/// # use ocaml_interop::*;
/// # ocaml! { fn ocaml_function(arg1: String) -> String; }
/// # fn test(cr: &'static mut OCamlRuntime) {
/// let arg1: OCaml<String> = "test".to_ocaml(cr);
/// let _ = ocaml_function(cr, &arg1);
/// }
/// ```
pub struct NoStaticDerefsForNonImmediates;

// Must fail with:
// error[E0502]: cannot borrow `*cr` as mutable because it is also borrowed as immutable
/// ```compile_fail
/// # use ocaml_interop::*;
/// # use ocaml_interop::bigarray::Array1;
/// # use std::borrow::Borrow;
/// # ocaml! { pub fn ocaml_function(arg1: Array1<u8>); }
/// # let _guard = &mut OCamlRuntime::init().unwrap();
/// # let cr = internal::recover_runtime_handle_mut();
/// let arr: Vec<u8> = (0..16).collect();
/// let oarr: OCaml<Array1<u8>> = arr.as_slice().to_ocaml(cr);
/// let slice: &[u8] = oarr.borrow();
/// let result = ocaml_function(cr, &oarr);
/// println!("{:?}", slice);
/// # ()
pub struct BigarraySliceEscapeCheck;

// A boxed value is dropped by the GC's finalizer on whichever thread runs the
// GC, so it must be `Send`.
// Must fail with:
// error[E0277]: `Rc<u8>` cannot be sent between threads safely
/// ```compile_fail
/// # use ocaml_interop::*;
/// # use std::rc::Rc;
/// # fn test(cr: &mut OCamlRuntime) {
/// let boxed: OCaml<DynBox<Rc<u8>>> = OCaml::box_value(cr, Rc::new(1));
/// # }
/// ```
pub struct DynBoxRequiresSend;

// A boxed value can be borrowed from several domains at once, so it must be
// `Sync`.
// Must fail with:
// error[E0277]: `Cell<u8>` cannot be shared between threads safely
/// ```compile_fail
/// # use ocaml_interop::*;
/// # use std::cell::Cell;
/// # fn test(cr: &mut OCamlRuntime) {
/// let boxed: OCaml<DynBox<Cell<u8>>> = OCaml::box_value(cr, Cell::new(1));
/// # }
/// ```
pub struct DynBoxRequiresSync;

// OCaml's char bigarray kind has 1-byte elements and a Rust `char` is 4 bytes,
// so `char` is not a bigarray element type.
// Must fail with:
// error[E0277]: the trait bound `char: BigarrayElt` is not satisfied
/// ```compile_fail
/// # use ocaml_interop::*;
/// # use ocaml_interop::bigarray::Array1;
/// # fn test(cr: &mut OCamlRuntime) {
/// let chars = ['a', 'b'];
/// let array: OCaml<Array1<char>> = chars.as_slice().to_ocaml(cr);
/// # }
/// ```
pub struct NoCharBigarrays;
// An unrooted argument of an exported function is only valid during the call,
// so it cannot be stored where it would outlive it.
// Must fail with:
// error[E0716]: temporary value dropped while borrowed
// (argument requires that borrow lasts for `'static`)
/// ```compile_fail
/// # use ocaml_interop::*;
/// # use std::cell::Cell;
/// thread_local! {
///     static STASH: Cell<Option<OCaml<'static, String>>> = const { Cell::new(None) };
/// }
///
/// #[ocaml_interop::export]
/// pub fn stash_argument(cr: &mut OCamlRuntime, text: OCaml<String>) {
///     STASH.with(|stash| stash.set(Some(text)));
/// }
/// ```
pub struct ExportArgumentsDoNotOutliveTheCall;

// The runtime handle of an exported function is only valid during the call.
// Must fail with:
// error[E0716]: temporary value dropped while borrowed
// (type annotation requires that borrow lasts for `'static`)
/// ```compile_fail
/// # use ocaml_interop::*;
/// #[ocaml_interop::export]
/// pub fn leak_runtime(cr: &mut OCamlRuntime, _unit: OCaml<()>) {
///     let leaked: &'static mut OCamlRuntime = cr;
/// }
/// ```
pub struct ExportRuntimeDoesNotOutliveTheCall;
