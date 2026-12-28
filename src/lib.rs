// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

#![doc(html_root_url = "https://docs.rs/ocaml-interop/0.12.0")]

//! _Zinc-iron alloy coating is used in parts that need very good corrosion protection._
//!
//! **API IS CONSIDERED UNSTABLE AT THE MOMENT AND IS LIKELY TO CHANGE IN THE FUTURE**
//!
//! **IMPORTANT: Starting with version `0.11.0` only OCaml 5.x is supported**
//!
//! [ocaml-interop](https://github.com/tizoc/ocaml-interop) is an OCaml<->Rust FFI with an emphasis
//! on safety inspired by [caml-oxide](https://github.com/stedolan/caml-oxide),
//! [ocaml-rs](https://github.com/zshipko/ocaml-rs) and [CAMLroot](https://arxiv.org/abs/1812.04905).
//!
//! ## Table of Contents
//!
//! - [Usage](#usage)
//!   * [Runtime Initialization and Management](#runtime-initialization-and-management)
//!   * [Acquiring and Using the OCaml Runtime Handle](#acquiring-and-using-the-ocaml-runtime-handle)
//!   * [OCaml value representation](#ocaml-value-representation)
//!   * [Converting between OCaml and Rust data](#converting-between-ocaml-and-rust-data)
//!   * [Calling convention](#calling-convention)
//!   * [OCaml exceptions](#ocaml-exceptions)
//!   * [Calling into OCaml from Rust](#calling-into-ocaml-from-rust)
//!   * [Calling into Rust from OCaml](#calling-into-rust-from-ocaml)
//!   * [Derive macros and binding generation](#derive-macros-and-binding-generation)
//! - [User Guides](user_guides)
//! - [References and links](#references-and-links)
//!
//! ## Usage
//!
//! This section provides a high-level overview of `ocaml-interop`. For detailed explanations,
//! tutorials, and best practices, please refer to the [User Guides module](user_guides).
//!
//! ### Runtime Initialization and Management
//!
//! Proper initialization and management of the OCaml runtime is crucial, especially when Rust
//! code drives the execution. This involves using [`OCamlRuntime::init`] and managing its
//! lifecycle with [`OCamlRuntimeStartupGuard`].
//!
//! For detailed information, see
//! [OCaml Runtime (Part 5)](user_guides::part5_managing_the_ocaml_runtime_for_rust_driven_programs).
//!
//! ### Acquiring and Using the OCaml Runtime Handle
//!
//! Most interop operations require an OCaml runtime handle (`cr: &mut OCamlRuntime`).
//! This handle is obtained differently depending on whether Rust calls OCaml or OCaml calls Rust.
//!
//! See these guides for more details:
//! - [Part 2: Fundamental Concepts](user_guides::part2_fundamental_concepts)
//! - [OCaml Runtime (Part 5)](user_guides::part5_managing_the_ocaml_runtime_for_rust_driven_programs)
//!
//! ### OCaml value representation
//!
//! OCaml values are represented in Rust using types like [`OCaml<'gc, T>`](OCaml),
//! [`BoxRoot<T>`](BoxRoot), and [`OCamlRef<'a, T>`](OCamlRef), each with specific roles
//! in memory management and GC interaction.
//!
//! Learn more in [Part 2: Fundamental Concepts](user_guides::part2_fundamental_concepts).
//!
//! ### Converting between OCaml and Rust data
//!
//! The traits [`FromOCaml`] and [`ToOCaml`] facilitate data conversion
//! between Rust and OCaml types.
//!
//! For conversion details and examples, refer to
//! [Part 2: Fundamental Concepts](user_guides::part2_fundamental_concepts), as well as the guides
//! on exporting and invoking functions.
//!
//! ### Calling convention
//!
//! `ocaml-interop` uses a caller-rooted argument convention for safety, where the caller is
//! responsible for ensuring arguments are rooted before a function call.
//!
//! This is explained further in [Part 2: Fundamental Concepts](user_guides::part2_fundamental_concepts).
//!
//! ### OCaml exceptions
//!
//! By default, Rust panics in exported functions are caught and translated to OCaml exceptions.
//! Conversely, OCaml exceptions raised during calls from Rust will result in Rust panics.
//!
//! For error handling strategies, see
//! [Part 2: Fundamental Concepts](user_guides::part2_fundamental_concepts) and
//! [Part 6: Advanced Topics](user_guides::part6_advanced_topics).
//!
//! ### Calling into OCaml from Rust
//!
//! To call OCaml functions from Rust, they typically need to be registered in OCaml
//! (e.g., using `Callback.register`) and then declared in Rust using the [`ocaml!`] macro.
//! This setup allows Rust to find and invoke these OCaml functions.
//!
//! For a comprehensive guide on calling OCaml functions from Rust,
//! including detailed examples and best practices, please see:
//! [Invoking OCaml Functions (Part 4)](user_guides::part4_invoking_ocaml_functions_from_rust).
//!
//! ### Calling into Rust from OCaml
//!
//! Rust functions can be exposed to OCaml using the [`#[ocaml_interop::export]`](export)
//! procedural macro, which handles FFI boilerplate, type marshalling, and panic safety.
//!
//! Attributes like `no_panic_catch`, `bytecode`, and `noalloc` allow customization.
//!
//! For a detailed guide, see
//! [Exporting Rust Functions (Part 3)](user_guides::part3_exporting_rust_functions_to_ocaml).
//!
//! ### Derive macros and binding generation
//!
//! Structs and enums can derive [`ToOCaml`](derive@ToOCaml), [`FromOCaml`](derive@FromOCaml),
//! [`DefaultOCamlMapping`](derive@DefaultOCamlMapping), and [`OCamlDescriber`](derive@OCamlDescriber)
//! for OCaml records, variants, and polymorphic variants. [`OCamlType`](derive@OCamlType) derives all of
//! them. The companion `ocaml-interop-bindgen`
//! crate can then generate matching OCaml type and `external` declarations directly from the Rust
//! definitions.
//!
//! See [Part 6](user_guides::part6_advanced_topics) and
//! [Part 8](user_guides::part8_binding_generation) of the guide.
//!
//! ## References and links
//!
//! - OCaml Manual: [Chapter 20  Interfacing C with OCaml](https://caml.inria.fr/pub/docs/manual-ocaml/intfc.html).
//! - [Safely Mixing OCaml and Rust](https://docs.google.com/viewer?a=v&pid=sites&srcid=ZGVmYXVsdGRvbWFpbnxtbHdvcmtzaG9wcGV8Z3g6NDNmNDlmNTcxMDk1YTRmNg) paper by Stephen Dolan.
//! - [Safely Mixing OCaml and Rust](https://www.youtube.com/watch?v=UXfcENNM_ts) talk by Stephen Dolan.
//! - [CAMLroot: revisiting the OCaml FFI](https://arxiv.org/abs/1812.04905).
//! - [caml-oxide](https://github.com/stedolan/caml-oxide), the code from that paper.
//! - [ocaml-rs](https://github.com/zshipko/ocaml-rs), another OCaml<->Rust FFI library.

extern crate self as ocaml_interop;

pub mod abi;
mod boxroot;
mod c_ffi;
mod closure;
mod conv;
pub mod describe;
mod error;
mod executor;
mod macros;
mod memory;
mod mlvalues;
mod record;
mod runtime;
#[doc = include_str!("../docs/README.md")]
pub mod user_guides;
mod value;

pub use crate::boxroot::BoxRoot;

pub use crate::closure::{OCamlFn1, OCamlFn2, OCamlFn3, OCamlFn4, OCamlFn5};
pub use crate::conv::{DefaultOCamlMapping, DefaultRustMapping, FromOCaml, ToOCaml};
pub use crate::describe::OCamlDescriber;
pub use crate::executor::{OCamlExecutor, OCamlExecutorWorker, OCamlJob, OCamlJobError};
pub use crate::memory::alloc_cons as cons;
pub use crate::memory::OCamlRef;
pub use crate::memory::{alloc_error, alloc_ok};
pub use crate::mlvalues::{
    bigarray, DynBox, OCamlBytes, OCamlException, OCamlFloat, OCamlFloatArray, OCamlInt,
    OCamlInt32, OCamlInt64, OCamlList, OCamlUniformArray, RawOCaml,
};
pub use crate::runtime::{OCamlRuntime, OCamlRuntimeStartupGuard};
pub use crate::value::{OCaml, OCamlParam};

/// Exports a Rust function to OCaml.
///
/// This procedural macro handles the complexities of the OCaml Foreign Function Interface (FFI),
/// allowing Rust functions to be called from OCaml code. It generates the necessary
/// `extern "C"` wrapper function and manages type conversions and memory safety.
///
/// ## Basic Usage
///
/// ```rust
/// use ocaml_interop::{OCaml, OCamlRuntime, OCamlBytes, OCamlInt, ToOCaml};
///
/// #[ocaml_interop::export]
/// pub fn process_bytes(cr: &mut OCamlRuntime, data: OCaml<OCamlBytes>) -> OCaml<OCamlInt> {
///     let length = isize::try_from(data.as_bytes().len()).expect("OCaml byte length fits in isize");
///     length.to_ocaml(cr)
/// }
/// ```
///
/// The macro generates an `extern "C"` function with the same identifier as the Rust function
/// (e.g., `process_bytes` in the example above).
///
/// ## Key Features
///
/// *   **Automatic FFI Boilerplate:** Generates the `extern "C"` wrapper and handles argument/return
///     value marshalling.
/// *   **Type Safety:** Utilizes types like [`OCaml<T>`] and [`BoxRoot<T>`] to provide safe
///     abstractions over OCaml values.
/// *   **Argument Handling:**
///     *   The first argument *must* be [`&mut OCamlRuntime`] (or [`&OCamlRuntime`] if `noalloc`
///         is used).
///     *   [`OCaml<'gc, T>`]: For OCaml values passed as arguments. These are *not* automatically
///         rooted by the macro. Their lifetime `'gc` is tied to the current function call's
///         [`OCamlRuntime`] scope. Root them explicitly (e.g., with [`BoxRoot<T>`]) if they need to
///         persist beyond this scope or be re-passed to OCaml.
///     *   [`BoxRoot<T>`]: If an argument is declared as `BoxRoot<T>`, the macro automatically
///         roots the incoming OCaml value before your function body executes. This ensures the value
///         is valid throughout the function, even across further OCaml calls.
///     *   **Direct Primitive Types:** Supports direct mapping for Rust primitive types like `f64`,
///         `i64`, `i32`, `bool`, and `isize` as arguments. The OCaml `external` declaration
///         must use corresponding `[@@unboxed]` or `[@untagged]` attributes.
/// *   **Return Types:**
///     *   Typically, functions return [`OCaml<T>`].
///     *   Direct primitive types (see above) can also be returned.
/// *   **Panic Handling:**
///     *   By default, Rust panics are caught and raised as the OCaml exception
///         `Ocaml_interop_c.Rust_panic of string`, which the `ocaml-interop-c` package defines,
///         or as `Failure` in a program that does not link that package and registers no
///         exception of its own (see Part 3 of the user guides).
///     *   This can be disabled with `#[ocaml_interop::export(no_panic_catch)]`. Use with caution.
/// *   **Bytecode Function Generation:**
///     *   A bytecode wrapper is generated automatically when OCaml needs one
///         (for example, when using direct primitive arguments/returns or more than 5 arguments).
///     *   Use `#[ocaml_interop::export(bytecode = "my_ocaml_bytecode_function_name")]` to override
///         the generated bytecode wrapper name.
///     *   The OCaml `external` declaration should then specify both the bytecode and native
///         function names (default bytecode name: `__ocaml_interop_<fn_name>_byte`), for example:
///         `external rust_fn : (int [@untagged]) -> (int [@untagged]) = "__ocaml_interop_rust_fn_byte" "rust_fn"`.
/// *   **`noalloc` Attribute:**
///     *   `#[ocaml_interop::export(noalloc)]` for functions that must not trigger OCaml GC
///         allocations.
///     *   Requires the runtime argument to be `cr: &OCamlRuntime` (immutable).
///     *   Implies `no_panic_catch`. Since Rust 1.81, an uncaught panic reaching the
///         `extern "C"` boundary aborts the process. Earlier versions could exhibit undefined behavior.
///     *   The corresponding OCaml `external` **must** be annotated with `[@@noalloc]`.
///     *   The user is responsible for ensuring no OCaml allocations occur in the Rust function body.
///
/// ## Argument and Return Value Conventions
///
/// The macro handles the conversion between OCaml's representation and Rust types.
///
/// ### OCaml Values
///
/// *   [`OCaml<T>`]: Represents an OCaml value that is not yet rooted. Its lifetime is tied to the
///     current OCaml runtime scope.
/// *   [`BoxRoot<T>`]: Represents an OCaml value that has been rooted and is protected from the OCaml
///     garbage collector. The `#[ocaml_interop::export]` macro can automatically root arguments
///     if they are specified as `BoxRoot<T>`.
///
/// ### Direct Primitive Type Mapping
///
/// For performance, certain Rust primitive types can be directly mapped to unboxed or untagged
/// OCaml types. This avoids boxing overhead.
///
/// | Rust Type | OCaml Type        | OCaml `external` Attribute(s) Needed |
/// | :-------- | :---------------- | :----------------------------------- |
/// | `f64`     | `float`           | `[@@unboxed]` (or on arg/ret type)   |
/// | `i64`     | `int64`           | `[@@unboxed]` (or on arg/ret type)   |
/// | `i32`     | `int32`           | `[@@unboxed]` (or on arg/ret type)   |
/// | `bool`    | `bool`            | `[@untagged]` (or `[@@untagged]`; OCaml 5.2+) |
/// | `isize`   | `int`             | `[@untagged]` (or `[@@untagged]`)             |
/// | `()`      | `unit`            | (Usually implicit for return)        |
///
/// **Example (OCaml `external` for direct primitives):**
/// ```ocaml
/// external process_primitive_values :
///   (int [@untagged]) ->
///   (bool [@untagged]) ->
///   (float [@unboxed]) ->
///   (int32 [@unboxed]) =
///   "__ocaml_interop_process_primitive_values_byte" "process_primitive_values"
/// ```
///
/// For more detailed information, refer to the user guides, particularly
/// [Exporting Rust Functions (Part 3)](user_guides::part3_exporting_rust_functions_to_ocaml)
///
/// [`OCaml<T>`]: OCaml
/// [`OCaml<'gc, T>`]: OCaml
/// [`BoxRoot<T>`]: BoxRoot
/// [`&mut OCamlRuntime`]: OCamlRuntime
/// [`&OCamlRuntime`]: OCamlRuntime
pub use ocaml_interop_derive::{
    export, DefaultOCamlMapping, FromOCaml, OCamlDescriber, OCamlType, ToOCaml,
};

#[doc(hidden)]
pub mod internal {
    pub use crate::abi::{run_version_check, LibraryVersions, THIS_LIBRARY};
    pub use crate::c_ffi::boxroot_teardown;
    // The shared thread registration count, which every copy of ocaml-interop
    // in a program uses (`c/lib/ocaml_interop.h` documents the rules). Tests
    // call these directly to stand in for another copy.
    pub use crate::c_ffi::{ocaml_interop_thread_acquire, ocaml_interop_thread_release};
    pub use crate::closure::OCamlClosure;
    pub use crate::describe::Describe;
    pub use crate::memory::{alloc_tuple, caml_alloc, store_field};
    pub use crate::mlvalues::tag;
    pub use crate::mlvalues::UNIT;
    pub use crate::ocaml_interop_is_float as is_float;
    pub use crate::ocaml_interop_known_record as known_record;
    pub use crate::record::{
        alloc_record, boxed_float_record_field, check_alias, check_struct, check_transparent,
        direction, first_known, float_record_field, record_layouts, store_record_field,
        DeclaredAlias, GenericFieldType, GenericRustFieldType, KnownRecord, KnownRepresentation,
        RecordOf, RepresentationOf, UnknownRecord, UnknownRepresentation,
    };
    pub use crate::runtime::internal::{
        registered_thread_count, thread_acquire_count, ExportRuntime,
    };
    pub use ocaml_sys::caml_hash_variant;
    use std::sync::atomic::{AtomicPtr, Ordering};
    pub use std::vec;

    /// The tagged integer that OCaml's `caml_hash_variant` gives a polymorphic variant.
    /// Derive macros evaluate this at compile time. The binding generator uses it
    /// without linking to the OCaml runtime.
    pub const fn hash_variant(name: &str) -> super::RawOCaml {
        let name = name.as_bytes();
        let mut hash = 0isize;
        // Widen each unsigned byte in a const context, where From is unavailable.
        let mut byte = [0; std::mem::size_of::<isize>()];
        let mut i = 0;
        while i < name.len() && name[i] != 0 {
            byte[0] = name[i];
            hash = hash
                .wrapping_mul(223)
                .wrapping_add(isize::from_le_bytes(byte));
            i += 1;
        }

        // OCaml uses a signed 31-bit hash on both 32- and 64-bit targets.
        // Add the integer tag bit, then sign-extend the resulting 32 bits.
        let tagged = (hash << 1) | 1;
        let shift = isize::BITS - 32;
        (tagged << shift) >> shift
    }

    // To bypass ocaml_sys::int_val unsafe declaration
    pub fn int_val(val: super::RawOCaml) -> isize {
        unsafe { ocaml_sys::int_val(val) }
    }

    /// Converts an OCaml `bool` to Rust. A bytecode stub receives every
    /// argument as an OCaml value, so a `bool` argument arrives tagged.
    pub fn bool_val(val: super::RawOCaml) -> bool {
        int_val(val) != 0
    }

    /// Reads a boxed OCaml `float`. Bytecode stubs that `#[export]`
    /// generates use it for `f64` arguments, which the bytecode interpreter
    /// passes boxed whatever their `[@unboxed]` attribute. It is not marked
    /// `unsafe`, but it is sound only on a live OCaml `float` read with the
    /// runtime lock held, which those stubs guarantee.
    pub fn float_val(val: super::RawOCaml) -> f64 {
        unsafe { crate::mlvalues::double::double_val(val) }
    }

    pub fn int32_val(val: super::RawOCaml) -> i32 {
        unsafe { crate::mlvalues::int32_val(val) }
    }

    pub fn int64_val(val: super::RawOCaml) -> i64 {
        unsafe { crate::mlvalues::int64_val(val) }
    }

    pub fn alloc_int32(val: i32) -> super::RawOCaml {
        unsafe { ocaml_sys::caml_copy_int32(val) }
    }

    pub fn alloc_int64(val: i64) -> super::RawOCaml {
        unsafe { ocaml_sys::caml_copy_int64(val) }
    }

    pub fn alloc_float(val: f64) -> super::RawOCaml {
        unsafe { ocaml_sys::caml_copy_double(val) }
    }

    pub fn make_ocaml_bool(val: bool) -> super::RawOCaml {
        unsafe { ocaml_sys::val_int(val as isize) }
    }

    pub fn make_ocaml_int(val: isize) -> super::RawOCaml {
        unsafe { ocaml_sys::val_int(val) }
    }

    /// The name under which the `ocaml-interop-c` package
    /// (`c/lib/ocaml_interop_c.ml`) registers `Ocaml_interop_c.Rust_panic`, the exception raised for a
    /// caught panic.
    ///
    /// Every copy of ocaml-interop linked into a program looks up this one
    /// name, so every library raises the same exception. It is a contract
    /// with every installed version of that package, so it never changes.
    const RUST_PANIC_EXCEPTION_NAME: &std::ffi::CStr = c"ocaml_interop.rust_panic";

    /// Address of the named-value slot that the registration of
    /// [`RUST_PANIC_EXCEPTION_NAME`] fills in, once OCaml has made it.
    ///
    /// The slot is cached, never the value in it. The runtime keeps the slot
    /// for the life of the program (registering the name again updates the
    /// same slot), and it is a generational global root, so the GC keeps it
    /// pointing at the constructor. The constructor itself is an ordinary heap
    /// block that moves when the GC promotes or compacts it, so a cached copy
    /// of the value would go stale. A missing registration is not cached, so a
    /// registration made later is still found; null means not found yet.
    ///
    /// Racing threads can only store the same address, so a plain store is
    /// enough and no further synchronisation is needed.
    static RUST_PANIC_EXCEPTION_SLOT: AtomicPtr<super::RawOCaml> =
        AtomicPtr::new(std::ptr::null_mut());

    /// Retrieves the constructor of the exception registered as
    /// [`RUST_PANIC_EXCEPTION_NAME`]: `Ocaml_interop_c.Rust_panic` in a
    /// program that links the `ocaml-interop-c` package.
    ///
    /// Returns `None` if nothing is registered under that name, as in a
    /// program that does not link the package and registers no exception of
    /// its own, such as one started from Rust. The constructor is read from its slot on every call; see
    /// [`RUST_PANIC_EXCEPTION_SLOT`].
    ///
    /// # Safety
    /// This function is unsafe because `ocaml_sys::caml_named_value` interacts with the OCaml
    /// runtime and must be called when the OCaml runtime lock is held and the runtime is initialized.
    unsafe fn get_rust_panic_exception_constructor() -> Option<super::RawOCaml> {
        let mut slot = RUST_PANIC_EXCEPTION_SLOT.load(Ordering::Acquire);
        if slot.is_null() {
            slot = ocaml_sys::caml_named_value(RUST_PANIC_EXCEPTION_NAME.as_ptr()).cast_mut();
            if slot.is_null() {
                return None;
            }
            RUST_PANIC_EXCEPTION_SLOT.store(slot, Ordering::Release);
        }
        Some(*slot)
    }

    /// Copies `msg` into a new OCaml string.
    ///
    /// OCaml strings may contain NUL bytes, so the message is copied whole.
    ///
    /// # Safety
    /// The current thread must hold the OCaml runtime lock. The result is not
    /// rooted, so the caller must not let the GC run before using it.
    unsafe fn alloc_panic_message(msg: &str) -> super::RawOCaml {
        ocaml_sys::caml_alloc_initialized_string(msg.len(), msg.as_ptr().cast())
    }

    /// Raises `Ocaml_interop_c.Rust_panic msg`, or `Failure msg` if nothing
    /// is registered as [`RUST_PANIC_EXCEPTION_NAME`], where `msg` is an
    /// OCaml string.
    ///
    /// The raise leaves this frame without returning or unwinding it, so the
    /// callers own nothing on the Rust heap by the time they get here.
    ///
    /// # Safety
    /// The current thread must hold the OCaml runtime lock, and `msg` must
    /// still be valid: nothing may have run the GC since it was allocated.
    unsafe fn raise_panic_message(msg: super::RawOCaml) -> ! {
        // The constructor is read after `msg` is allocated, because that
        // allocation can run the GC, which moves the constructor. Looking it
        // up does not allocate, and both raise functions root their
        // arguments before they allocate the exception.
        match get_rust_panic_exception_constructor() {
            Some(constructor) => ocaml_sys::caml_raise_with_arg(constructor, msg),
            None => ocaml_sys::caml_failwith_value(msg),
        }
        // Neither function returns.
        std::process::abort();
    }

    /// Raises the OCaml exception for a Rust panic with message `msg`.
    ///
    /// The exception is `Ocaml_interop_c.Rust_panic msg`, which the
    /// `ocaml-interop-c` package defines and registers, so every library in
    /// the program raises the same one. A program that does not link that
    /// package may register an exception of its own under the same name,
    /// `"ocaml_interop.rust_panic"`, and otherwise gets `Failure msg`. This
    /// function never returns: control passes to the nearest OCaml exception
    /// handler.
    ///
    /// # Safety
    /// The OCaml runtime must be initialized and the current thread must hold
    /// the OCaml runtime lock. The raise skips Rust destructors in the frames
    /// between here and the OCaml handler, so the caller must not own
    /// anything that needs dropping.
    pub unsafe fn raise_rust_panic_exception(msg: &str) {
        raise_panic_message(alloc_panic_message(msg));
    }

    /// Takes the payload of a panic caught by `#[export]` and raises it as an
    /// OCaml exception, as [`raise_rust_panic_exception`] describes.
    ///
    /// The payload and every copy of its message are dropped before the
    /// raise, because the raise leaves this frame without running its
    /// destructors. Payloads other than `&str` and `String` raise a generic
    /// message.
    ///
    /// # Safety
    /// The OCaml runtime must be initialized and the current thread must hold
    /// the OCaml runtime lock. The raise skips Rust destructors, so the caller
    /// must own nothing that needs dropping after handing over the payload.
    pub unsafe fn process_panic_payload_and_raise_ocaml_exception(
        panic_payload: Box<dyn ::std::any::Any + Send>,
    ) -> ! {
        let msg = match panic_payload.downcast::<String>() {
            Ok(msg) => *msg,
            Err(panic_payload) => match panic_payload.downcast_ref::<&str>() {
                Some(msg) => (*msg).to_owned(),
                None => "Rust panic occurred, but unable to extract panic message.".to_owned(),
            },
        };
        let ocaml_msg = alloc_panic_message(&msg);
        // Freeing Rust memory does not touch the OCaml heap, so `ocaml_msg`
        // stays valid until it is raised.
        drop(msg);
        raise_panic_message(ocaml_msg)
    }
}

#[doc(hidden)]
#[cfg(doctest)]
pub mod compile_fail_tests;

#[doc(hidden)]
#[cfg(test)]
mod compile_ok_tests;
