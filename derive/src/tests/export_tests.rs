// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

//! Expansion tests for `#[ocaml_interop::export]`.
//!
//! Each test writes its function body once and splices it into both the input
//! and the expected expansion, and states only the parts of the expansion that
//! depend on its signature and attributes. The panic-catching wrapper and the
//! bytecode arity check come from the generator itself and are covered by
//! their own tests.

use crate::export::codegen::{bytecode_arity_check, catch_panics};
use crate::export_internal_logic;

use pretty_assertions::assert_eq;
use proc_macro2::TokenStream;
use quote::{format_ident, quote};

/// Expands `input_function` as `#[export(attributes)]` and asserts that the
/// expansion succeeds and matches `expected`, compared as token strings.
fn assert_expands_to(attributes: TokenStream, input_function: TokenStream, expected: TokenStream) {
    let expansion = export_internal_logic(attributes, input_function)
        .unwrap_or_else(|e| panic!("Macro expansion failed: {e}"));
    // Every export has a signature function for bindgen. The generator tests
    // exercise its contents, while these compare both FFI entry points.
    let mut actual: syn::File = syn::parse2(expansion).unwrap();
    let expected: syn::File = syn::parse2(expected).unwrap();
    let syn::Item::Fn(native) = &actual.items[0] else {
        panic!("missing native function");
    };
    let signature_name = format_ident!("__ocaml_interop_signature_of_{}", native.sig.ident);
    let syn::Item::Fn(description) = actual.items.remove(1) else {
        panic!("missing function description");
    };
    assert_eq!(description.sig.ident, signature_name);
    assert_eq!(
        quote! { #actual }.to_string(),
        quote! { #expected }.to_string()
    );
}

/// Asserts that expanding `input_function` as `#[export(attributes)]` fails
/// with an error message containing `expected_message`.
fn assert_rejected(attributes: TokenStream, input_function: TokenStream, expected_message: &str) {
    match export_internal_logic(attributes, input_function) {
        Ok(expansion) => panic!("Macro expansion should have failed, got: {expansion}"),
        Err(e) => {
            let message = e.to_string();
            assert!(
                message.contains(expected_message),
                "Expected an error containing {expected_message:?}, got: {message}"
            );
        }
    }
}

/// The lines that set up the runtime handle as `cr` of type `runtime_ty`,
/// borrowed from a value local to the call so that it cannot outlive it.
fn expected_runtime(runtime_ty: TokenStream) -> TokenStream {
    quote! {
        let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::ExportRuntime::recover() };
        let cr : #runtime_ty = &mut __ocaml_interop_runtime;
    }
}

/// The line that turns the raw argument `name` into an unrooted value of the
/// declared type `declared` (an `OCaml<inner>`).
fn expected_ocaml_arg(name: &str, declared: TokenStream, inner: TokenStream) -> TokenStream {
    let name = format_ident!("{name}");
    quote! {
        let #name: #declared = unsafe { ::ocaml_interop::OCaml::<#inner>::new(cr, #name) };
    }
}

/// The line that roots the raw argument `name` as the declared type
/// `declared` (a `BoxRoot<inner>`).
fn expected_boxroot_arg(name: &str, declared: TokenStream, inner: TokenStream) -> TokenStream {
    let name = format_ident!("{name}");
    quote! {
        let #name: #declared = ::ocaml_interop::BoxRoot::new(unsafe {
            ::ocaml_interop::OCaml::<#inner>::new(cr, #name)
        });
    }
}

/// Runs `body`, whose result has type `ty`, and returns it: as a raw OCaml
/// value when `ocaml_result` is set, or unchanged for a primitive.
fn expected_result(ty: TokenStream, body: &TokenStream, ocaml_result: bool) -> TokenStream {
    let returned = if ocaml_result {
        quote! { unsafe { result_from_body.raw() } }
    } else {
        quote! { result_from_body }
    };
    quote! {
        let result_from_body: #ty = { #body };
        #returned
    }
}

/// The native function for `signature` (`pub extern "C" fn ...`) running
/// `logic`, inside the panic-catching wrapper when `catch` is set.
fn expected_native_fn(signature: TokenStream, logic: TokenStream, catch: bool) -> TokenStream {
    let logic = if catch { catch_panics(logic) } else { logic };
    quote! {
        #[no_mangle]
        #signature { #logic }
    }
}

/// The signature of a native function `name` whose arguments `args` and
/// result are all OCaml values.
fn raw_signature(name: &str, args: &[&str]) -> TokenStream {
    let name = format_ident!("{name}");
    let args = args.iter().map(|arg| format_ident!("{arg}"));
    quote! {
        pub extern "C" fn #name(#(#args: ::ocaml_interop::RawOCaml),*) -> ::ocaml_interop::RawOCaml
    }
}

/// The panic-catching native function `name` whose arguments `args` are all
/// OCaml values, set up by `setups`, and whose `body` returns an OCaml value
/// of type `result_ty`.
fn expected_ocaml_fn(
    name: &str,
    args: &[&str],
    runtime_ty: TokenStream,
    setups: TokenStream,
    result_ty: TokenStream,
    body: &TokenStream,
) -> TokenStream {
    let runtime = expected_runtime(runtime_ty);
    let result = expected_result(result_ty, body, true);
    expected_native_fn(
        raw_signature(name, args),
        quote! { #runtime #setups #result },
        true,
    )
}

/// Asserts that `input_function`, exported with `bytecode = "<name>_byte"`,
/// expands to `native` followed by a bytecode shim that passes its single
/// OCaml argument through and returns the result unconverted.
fn assert_expands_with_bytecode(name: &str, input_function: TokenStream, native: TokenStream) {
    let bytecode_name = format!("{name}_byte");
    let bytecode = expected_bytecode_fn(
        &bytecode_name,
        name,
        &[(quote! { ::ocaml_interop::RawOCaml }, quote! {})],
        quote! { ::ocaml_interop::RawOCaml },
        quote! { result },
    );
    assert_expands_to(
        quote! { bytecode = #bytecode_name },
        input_function,
        quote! { #native #bytecode },
    );
}

/// The bytecode shim `bytecode_name` that converts each argument with its
/// entry of `conversions` (none for an OCaml value), calls `native_name`, and
/// converts its result with `convert_result`.
///
/// With at most five arguments the bytecode interpreter passes them as
/// separate parameters; with more it passes an `argv` array and a count, which
/// the shim reads and checks.
fn expected_bytecode_fn(
    bytecode_name: &str,
    native_name: &str,
    conversions: &[(TokenStream, TokenStream)],
    native_return: TokenStream,
    convert_result: TokenStream,
) -> TokenStream {
    let bytecode_name = format_ident!("{bytecode_name}");
    let native_params = conversions.iter().map(|(ty, _)| ty);
    let raw_names: Vec<_> = (0..conversions.len())
        .map(|index| format_ident!("__ocaml_interop_arg_{index}"))
        .collect();
    let arguments = conversions
        .iter()
        .zip(&raw_names)
        .map(|((_, conversion), raw)| {
            if conversion.is_empty() {
                quote! { #raw }
            } else {
                quote! { #conversion(#raw) }
            }
        });
    let (attrs, params, setup) = if raw_names.len() <= 5 {
        (
            quote! {},
            quote! { #(#raw_names: ::ocaml_interop::RawOCaml),* },
            quote! {},
        )
    } else {
        let arity_check = bytecode_arity_check(&bytecode_name, raw_names.len());
        let indices = 0..raw_names.len();
        (
            quote! { #[allow(clippy::not_unsafe_ptr_arg_deref)] },
            quote! { argv: *mut ::ocaml_interop::RawOCaml, argn: ::std::os::raw::c_int },
            quote! {
                #arity_check
                #(let #raw_names = unsafe { ::core::ptr::read(argv.add(#indices)) };)*
            },
        )
    };
    let native_declaration = quote! {
            extern "C" {
                #[link_name = #native_name]
                fn __ocaml_interop_native(#(#raw_names: #native_params),*) -> #native_return;
            }
    };
    quote! {
        #[doc(hidden)]
        #[no_mangle]
        #attrs
        pub extern "C" fn #bytecode_name(#params) -> ::ocaml_interop::RawOCaml {
            #native_declaration
            #setup
            let result = unsafe { __ocaml_interop_native(#(#arguments),*) };
            #convert_result
        }
    }
}

/// The expansion of `fn #name(cr: &mut OCamlRuntime, _unused: OCaml<()>)`
/// running `body`, with or without panic catching.
fn expected_unit_fn(name: &str, body: &TokenStream, catch: bool) -> TokenStream {
    let runtime = expected_runtime(quote! { &mut OCamlRuntime });
    let unused = expected_ocaml_arg("_unused", quote! { OCaml<()> }, quote! { () });
    let logic = quote! {
        #runtime
        #unused
        { #body };
        ::ocaml_interop::internal::UNIT
    };
    expected_native_fn(raw_signature(name, &["_unused"]), logic, catch)
}

/// The wrapper catches a panic and raises it in OCaml rather than letting it
/// unwind into OCaml's frames, and runs the logic it wraps.
#[test]
fn test_catch_panics_raises_caught_panics_in_ocaml() {
    let wrapped = catch_panics(quote! { the_logic() }).to_string();
    for expected in [
        ":: std :: panic :: catch_unwind",
        "the_logic ()",
        ":: ocaml_interop :: internal :: process_panic_payload_and_raise_ocaml_exception (panic_payload)",
    ] {
        assert!(wrapped.contains(expected), "{expected:?} missing from {wrapped}");
    }
    assert!(
        !wrapped.contains("unreachable"),
        "redundant panic after raise: {wrapped}"
    );
}

/// In debug builds, a bytecode shim panics when called with the wrong number
/// of arguments.
#[test]
fn test_bytecode_arity_check_compares_argn() {
    let check = bytecode_arity_check(&format_ident!("f_byte"), 3).to_string();
    for expected in [
        "cfg ! (debug_assertions)",
        "(argn as usize) != 3usize",
        "stringify ! (f_byte)",
    ] {
        assert!(
            check.contains(expected),
            "{expected:?} missing from {check}"
        );
    }
}

#[test]
fn test_simple_function_no_args_no_return() {
    let body = quote! { println!("Test"); };
    let input_function = quote! {
        pub fn simple_test_fn(cr: &mut OCamlRuntime, _unused: OCaml<()>) { #body }
    };
    let expected = expected_unit_fn("simple_test_fn", &body, true);
    assert_expands_to(quote! {}, input_function, expected);
}

/// Numeric primitive arguments and results are passed through unconverted.
#[test]
fn test_primitive_arg_and_return() {
    let cases = [
        (
            "multiply_by_two",
            "num",
            quote! { f64 },
            quote! { num * 2.0 },
        ),
        ("process_i64", "val", quote! { i64 }, quote! { val * 2 }),
    ];
    for (name, arg, ty, body) in cases {
        let name = format_ident!("{name}");
        let arg = format_ident!("{arg}");
        let input_function = quote! {
            pub fn #name(cr: &mut OCamlRuntime, #arg: #ty) -> #ty { #body }
        };
        let runtime = expected_runtime(quote! { &mut OCamlRuntime });
        let result = expected_result(ty.clone(), &body, false);
        let expected = expected_native_fn(
            quote! { pub extern "C" fn #name(#arg: #ty) -> #ty },
            quote! { #runtime #result },
            true,
        );
        let (convert, alloc) = if ty.to_string() == "f64" {
            (
                quote! { ::ocaml_interop::internal::float_val },
                quote! { ::ocaml_interop::internal::alloc_float(result) },
            )
        } else {
            (
                quote! { ::ocaml_interop::internal::int64_val },
                quote! { ::ocaml_interop::internal::alloc_int64(result) },
            )
        };
        let bytecode = expected_bytecode_fn(
            &format!("__ocaml_interop_{name}_byte"),
            &name.to_string(),
            &[(ty.clone(), convert)],
            ty,
            alloc,
        );
        assert_expands_to(quote! {}, input_function, quote! { #expected #bytecode });
    }
}

/// An untagged bool crosses the native ABI as an entire machine word.
#[test]
fn test_bool_arg_and_return() {
    let body = quote! { !val };
    let input_function = quote! {
        pub fn process_bool(cr: &mut OCamlRuntime, val: bool) -> bool { #body }
    };
    let runtime = expected_runtime(quote! { &mut OCamlRuntime });
    let native = expected_native_fn(
        quote! { pub extern "C" fn process_bool(__ocaml_interop_arg_0: isize) -> isize },
        quote! {
            #runtime
            let val: bool = __ocaml_interop_arg_0 != 0;
            let result_from_body: bool = { #body };
            result_from_body as isize
        },
        true,
    );
    let bytecode = expected_bytecode_fn(
        "process_bool_byte",
        "process_bool",
        &[(
            quote! { isize },
            quote! { ::ocaml_interop::internal::int_val },
        )],
        quote! { isize },
        quote! { ::ocaml_interop::internal::make_ocaml_int(result) },
    );
    assert_expands_to(
        quote! { bytecode = "process_bool_byte" },
        input_function,
        quote! { #native #bytecode },
    );
}

#[test]
fn test_error_unwind_abi() {
    assert_rejected(
        quote! {},
        quote! { pub extern "C-unwind" fn unwinding_fn(cr: &mut OCamlRuntime, num: f64) -> f64 { num } },
        r#"must use the `extern "C"` ABI"#,
    );
}

#[test]
fn test_return_leaves_only_the_exported_body() {
    let inner = quote! {
        let closure = |x: i64| { return x; };
        let future = async { return 1; };
        fn function(x: i64) -> i64 { return x; }
    };
    let input_function = quote! {
        pub fn early(cr: &mut OCamlRuntime, a: OCaml<String>) -> OCaml<String> {
            #inner
            if closure(1) == function(1) { return a; }
            a
        }
    };
    let runtime = expected_runtime(quote! { &mut OCamlRuntime });
    let a = expected_ocaml_arg("a", quote! { OCaml<String> }, quote! { String });
    let expected = expected_native_fn(
        raw_signature("early", &["a"]),
        quote! {
            #runtime
            #a
            let result_from_body: OCaml<String> = '__ocaml_interop_body: {
                #inner
                if closure(1) == function(1) { break '__ocaml_interop_body a; }
                a
            };
            unsafe { result_from_body.raw() }
        },
        true,
    );
    assert_expands_to(quote! {}, input_function, expected);
}

/// An `OCaml<T>` argument is left unrooted; a `BoxRoot<T>` one is rooted.
#[test]
fn test_ocaml_and_boxroot_string_args() {
    let body = quote! {
        let rust_name: String = name.to_rust();
        OCaml::of_rust(cr, &rust_name)
    };
    let cases = [
        (
            quote! { OCaml<String> },
            expected_ocaml_arg("name", quote! { OCaml<String> }, quote! { String }),
        ),
        (
            quote! { BoxRoot<String> },
            expected_boxroot_arg("name", quote! { BoxRoot<String> }, quote! { String }),
        ),
    ];
    for (arg_ty, arg_setup) in cases {
        let input_function = quote! {
            pub fn greet(cr: &mut OCamlRuntime, name: #arg_ty) -> OCaml<String> { #body }
        };
        let runtime = expected_runtime(quote! { &mut OCamlRuntime });
        let result = expected_result(quote! { OCaml<String> }, &body, true);
        let expected = expected_native_fn(
            raw_signature("greet", &["name"]),
            quote! { #runtime #arg_setup #result },
            true,
        );
        assert_expands_to(quote! {}, input_function, expected);
    }
}

#[test]
fn test_no_panic_catch_attribute() {
    let body = quote! { println!("Potentially panicking function"); };
    let input_function = quote! {
        pub fn function_that_might_panic(cr: &mut OCamlRuntime, _unused: OCaml<()>) { #body }
    };
    let expected = expected_unit_fn("function_that_might_panic", &body, false);
    assert_expands_to(quote! { no_panic_catch }, input_function, expected);
}

#[test]
fn test_bytecode_attribute_simple() {
    let body = quote! { println!("Test"); };
    let input_function = quote! {
        pub fn test_fn(cr: &mut OCamlRuntime, _unused: OCaml<()>) { #body }
    };
    let native = expected_unit_fn("test_fn", &body, true);
    assert_expands_with_bytecode("test_fn", input_function, native);
}

#[test]
fn test_bytecode_attribute_with_int_arg_and_return() {
    let body = quote! {
        let rust_num: i64 = num.to_rust();
        OCaml::of_rust(cr, &(rust_num + 1))
    };
    let input_function = quote! {
        pub fn add_one(cr: &mut OCamlRuntime, num: OCaml<OCamlInt>) -> OCaml<OCamlInt> { #body }
    };
    let num = expected_ocaml_arg("num", quote! { OCaml<OCamlInt> }, quote! { OCamlInt });
    let native = expected_ocaml_fn(
        "add_one",
        &["num"],
        quote! { &mut OCamlRuntime },
        num,
        quote! { OCaml<OCamlInt> },
        &body,
    );
    assert_expands_with_bytecode("add_one", input_function, native);
}

/// OCaml arguments become raw values in the native signature; primitives keep
/// their type and need no setup.
#[test]
fn test_multiple_args_mixed_types() {
    let body = quote! {
        let rust_name: String = name.to_rust();
        let rust_count: i64 = count.to_rust();
        let rust_is_active: bool = is_active.to_rust();
        OCaml::of_rust(cr, &format!("{} {} {} {}", rust_name, rust_count, rust_is_active, score))
    };
    let input_function = quote! {
        pub fn process_data(
            cr: &mut OCamlRuntime,
            name: OCaml<String>,
            count: OCaml<OCamlInt>,
            is_active: OCaml<bool>,
            score: f64
        ) -> OCaml<String> { #body }
    };
    let runtime = expected_runtime(quote! { &mut OCamlRuntime });
    let name = expected_ocaml_arg("name", quote! { OCaml<String> }, quote! { String });
    let count = expected_ocaml_arg("count", quote! { OCaml<OCamlInt> }, quote! { OCamlInt });
    let is_active = expected_ocaml_arg("is_active", quote! { OCaml<bool> }, quote! { bool });
    let result = expected_result(quote! { OCaml<String> }, &body, true);
    let expected = expected_native_fn(
        quote! {
            pub extern "C" fn process_data(
                name: ::ocaml_interop::RawOCaml,
                count: ::ocaml_interop::RawOCaml,
                is_active: ::ocaml_interop::RawOCaml,
                score: f64
            ) -> ::ocaml_interop::RawOCaml
        },
        quote! { #runtime #name #count #is_active #result },
        true,
    );
    let raw = quote! { ::ocaml_interop::RawOCaml };
    let bytecode = expected_bytecode_fn(
        "__ocaml_interop_process_data_byte",
        "process_data",
        &[
            (raw.clone(), quote! {}),
            (raw.clone(), quote! {}),
            (raw.clone(), quote! {}),
            (
                quote! { f64 },
                quote! { ::ocaml_interop::internal::float_val },
            ),
        ],
        raw,
        quote! { result },
    );
    assert_expands_to(quote! {}, input_function, quote! { #expected #bytecode });
}

/// Generic OCaml types are passed to `OCaml::new` whole.
#[test]
fn test_complex_ocaml_types_list_option() {
    let body = quote! {
        let rust_list: Vec<String> = list.to_rust();
        let rust_threshold: i64 = threshold.to_rust();
        OCaml::of_rust(cr, &(rust_list.len() as i64 > rust_threshold).then_some(0i64))
    };
    let input_function = quote! {
        pub fn process_string_list(
            cr: &mut OCamlRuntime,
            list: OCaml<OCamlList<String>>,
            threshold: OCaml<OCamlInt>
        ) -> OCaml<Option<i64>> { #body }
    };
    let list = expected_ocaml_arg(
        "list",
        quote! { OCaml<OCamlList<String> > },
        quote! { OCamlList<String> },
    );
    let threshold =
        expected_ocaml_arg("threshold", quote! { OCaml<OCamlInt> }, quote! { OCamlInt });
    let expected = expected_ocaml_fn(
        "process_string_list",
        &["list", "threshold"],
        quote! { &mut OCamlRuntime },
        quote! { #list #threshold },
        quote! { OCaml<Option<i64> > },
        &body,
    );
    assert_expands_to(quote! {}, input_function, expected);
}

/// Fully qualified paths in the signature are kept as written.
#[test]
fn test_fully_qualified_paths_args_and_return() {
    let body = quote! {
        let rust_count: i64 = count.to_rust(cr);
        ::ocaml_interop::OCaml::of_rust(cr, &format!("{}: {}", name.to_rust::<String>(), rust_count))
    };
    let input_function = quote! {
        pub fn process_fully_qualified(
            cr: &mut ::ocaml_interop::OCamlRuntime,
            name: ::ocaml_interop::OCaml<String>,
            count: ::ocaml_interop::BoxRoot<::ocaml_interop::OCamlInt>
        ) -> ::ocaml_interop::OCaml<String> { #body }
    };
    let name = expected_ocaml_arg(
        "name",
        quote! { ::ocaml_interop::OCaml<String> },
        quote! { String },
    );
    let count = expected_boxroot_arg(
        "count",
        quote! { ::ocaml_interop::BoxRoot<::ocaml_interop::OCamlInt> },
        quote! { ::ocaml_interop::OCamlInt },
    );
    let expected = expected_ocaml_fn(
        "process_fully_qualified",
        &["name", "count"],
        quote! { &mut ::ocaml_interop::OCamlRuntime },
        quote! { #name #count },
        quote! { ::ocaml_interop::OCaml<String> },
        &body,
    );
    assert_expands_to(quote! {}, input_function, expected);
}

#[test]
fn test_error_no_args_other_than_runtime() {
    assert_rejected(
        quote! {},
        quote! { pub fn only_runtime_arg_fn(cr: &mut OCamlRuntime) {} },
        "OCaml functions must take at least one argument in addition to the OCamlRuntime",
    );
}

/// A `noalloc` export borrows the runtime immutably and does not catch panics.
#[test]
fn test_noalloc_attribute_simple() {
    let input_function = quote! {
        pub fn simple_noalloc_fn(cr: &OCamlRuntime, _unused: OCaml<()>) {}
    };
    let unused = expected_ocaml_arg("_unused", quote! { OCaml<()> }, quote! { () });
    let expected = expected_native_fn(
        raw_signature("simple_noalloc_fn", &["_unused"]),
        quote! {
            let __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::ExportRuntime::recover() };
            let cr : &OCamlRuntime = &__ocaml_interop_runtime;
            #unused
            {};
            ::ocaml_interop::internal::UNIT
        },
        false,
    );
    assert_expands_to(quote! { noalloc }, input_function, expected);
}

#[test]
fn test_error_noalloc_with_mutable_runtime() {
    assert_rejected(
        quote! { noalloc },
        quote! { pub fn noalloc_mutable_fail(cr: &mut OCamlRuntime, _unused: OCaml<()>) {} },
        "When `noalloc` is used, OCaml runtime argument must be an immutable reference (e.g., &OCamlRuntime)",
    );
}

#[test]
fn test_error_alloc_with_immutable_runtime() {
    assert_rejected(
        quote! {},
        quote! { pub fn alloc_immutable_fail(cr: &OCamlRuntime, _unused: OCaml<()>) {} },
        "OCaml runtime argument must be a mutable reference (e.g., &mut OCamlRuntime). Use `#[export(noalloc)]` for an immutable reference.",
    );
}

/// The bytecode shim converts each primitive argument from its OCaml value and
/// the primitive result back to one.
#[test]
fn test_bytecode_all_primitives_args_and_return() {
    let body = quote! {
        let ocaml_int_val: i64 = arg_ocaml_int.to_rust();
        arg_i64 + (arg_f64 as i64) + (arg_bool as i64) + (arg_isize as i64) + (arg_i32 as i64) + ocaml_int_val
    };
    let input_function = quote! {
        pub fn process_all_primitives(
            cr: &mut OCamlRuntime,
            arg_i64: i64,
            arg_f64: f64,
            arg_bool: bool,
            arg_isize: isize,
            arg_i32: i32,
            arg_ocaml_int: OCaml<OCamlInt>
        ) -> i64 { #body }
    };
    let runtime = expected_runtime(quote! { &mut OCamlRuntime });
    let ocaml_int = expected_ocaml_arg(
        "arg_ocaml_int",
        quote! { OCaml<OCamlInt> },
        quote! { OCamlInt },
    );
    let result = expected_result(quote! { i64 }, &body, false);
    let native = expected_native_fn(
        quote! {
            pub extern "C" fn process_all_primitives(
                arg_i64: i64,
                arg_f64: f64,
                __ocaml_interop_arg_2: isize,
                arg_isize: isize,
                arg_i32: i32,
                arg_ocaml_int: ::ocaml_interop::RawOCaml
            ) -> i64
        },
        quote! {
            #runtime
            let arg_bool: bool = __ocaml_interop_arg_2 != 0;
            #ocaml_int
            #result
        },
        true,
    );
    let bytecode = expected_bytecode_fn(
        "process_all_primitives_byte",
        "process_all_primitives",
        &[
            (
                quote! { i64 },
                quote! { ::ocaml_interop::internal::int64_val },
            ),
            (
                quote! { f64 },
                quote! { ::ocaml_interop::internal::float_val },
            ),
            (
                quote! { isize },
                quote! { ::ocaml_interop::internal::int_val },
            ),
            (
                quote! { isize },
                quote! { ::ocaml_interop::internal::int_val },
            ),
            (
                quote! { i32 },
                quote! { ::ocaml_interop::internal::int32_val },
            ),
            (quote! { ::ocaml_interop::RawOCaml }, quote! {}),
        ],
        quote! { i64 },
        quote! { ::ocaml_interop::internal::alloc_int64(result) },
    );
    assert_expands_to(
        quote! { bytecode = "process_all_primitives_byte" },
        input_function,
        quote! { #native #bytecode },
    );
}

#[test]
fn test_lifetimes_in_ocaml_types() {
    let expand =
        |input_function| export_internal_logic(quote! {}, input_function).map(|ts| ts.to_string());
    let explicit = expand(quote! {
        pub fn same(cr: &mut OCamlRuntime, s: OCaml<'_, String>) -> OCaml<'_, String> { s }
    });
    let elided = expand(quote! {
        pub fn same(cr: &mut OCamlRuntime, s: OCaml<String>) -> OCaml<String> { s }
    });
    // The only difference is in the types written by the user
    assert_eq!(
        explicit.unwrap().replace("OCaml < '_ , ", "OCaml < "),
        elided.unwrap()
    );
}

#[test]
fn test_bytecode_names() {
    let input = quote! {
        pub fn test_fn(cr: &mut OCamlRuntime, arg: OCaml<OCamlInt>) -> OCaml<OCamlInt> { arg }
    };
    assert_rejected(
        quote! { bytecode = "test-fn" },
        input.clone(),
        "`test-fn` is not a valid name",
    );
    let generated = export_internal_logic(quote! { bytecode = "r#type" }, input)
        .unwrap()
        .to_string();
    assert!(
        generated.contains("fn r#type"),
        "Unexpected code: {generated}"
    );
}

#[test]
fn test_bytecode_arity_and_auto_generation() {
    for count in 1..=7 {
        let args = (0..count).map(|i| format_ident!("arg{i}"));
        let input = quote! {
            pub fn sum(_cr: &mut OCamlRuntime, #(#args: OCaml<OCamlInt>),*) {}
        };
        for explicit in [true, false] {
            let attrs = if explicit {
                quote! { bytecode = "sum_byte" }
            } else {
                quote! {}
            };
            let generated = export_internal_logic(attrs, input.clone())
                .unwrap()
                .to_string();
            assert_eq!(generated.contains("argv"), count > 5, "{count} args");
            let name = if explicit {
                "sum_byte"
            } else {
                "__ocaml_interop_sum_byte"
            };
            assert_eq!(
                generated.contains(name),
                explicit || count > 5,
                "{count} args"
            );
        }
    }
}

#[test]
fn test_export_attributes_on_native_and_generated_functions() {
    let attrs = quote! {
        #[doc = " Halves a number."]
        #[allow(deprecated, clippy::all)]
        #[expect(unused_variables, reason = "unused runtime")]
        #[inline(never)]
    };
    let input = quote! {
        #attrs
        pub fn half(cr: &mut OCamlRuntime, num: f64) -> f64 { num / 2.0 }
    };
    let expanded = export_internal_logic(quote! {}, input).unwrap();
    let generated: syn::File = syn::parse2(expanded).unwrap();
    let exceptions = quote! {
        #[allow(deprecated, clippy::all)]
        #[allow(unused_variables, reason = "unused runtime")]
    };
    assert_eq!(generated.items.len(), 3);
    for item in generated.items {
        let syn::Item::Fn(function) = item else {
            panic!("expected a function");
        };
        let expected = match function.sig.ident.to_string().as_str() {
            "half" => quote! { #attrs #[no_mangle] },
            "__ocaml_interop_half_byte" => quote! { #[doc(hidden)] #[no_mangle] #exceptions },
            "__ocaml_interop_signature_of_half" => quote! { #[doc(hidden)] #exceptions },
            name => panic!("unexpected function {name}"),
        };
        let actual = function.attrs;
        assert_eq!(quote!(#(#actual)*).to_string(), expected.to_string());
    }
}

#[test]
fn test_export_runtime_paths_and_patterns() {
    let export = |runtime: TokenStream| {
        quote! { pub fn function(#runtime, a: OCaml<String>) {} }
    };
    for runtime in [
        quote! { _: &mut prelude::OCamlRuntime },
        quote! { mut cr: &mut ::ocaml_interop::OCamlRuntime },
    ] {
        let expanded = export_internal_logic(quote! {}, export(runtime)).unwrap();
        syn::parse2::<syn::File>(expanded).unwrap();
    }
    for ty in [
        quote! { Runtime },
        quote! { OCamlRuntime<u8> },
        quote! { (OCamlRuntime,) },
    ] {
        assert_rejected(
            quote! {},
            export(quote! { cr: &mut #ty }),
            "OCamlRuntime reference",
        );
    }
    assert_rejected(
        quote! {},
        export(quote! { ref cr: &mut OCamlRuntime }),
        "an identifier or `_`",
    );
}

#[test]
fn test_export_rejects_symbol_renaming() {
    for attr in [
        quote! { #[export_name = "other"] },
        quote! { #[unsafe(export_name = "other")] },
    ] {
        assert_rejected(
            quote! {},
            quote! { #attr pub fn function(cr: &mut OCamlRuntime, a: OCaml<String>) {} },
            "`export_name` is not supported",
        );
    }
}
