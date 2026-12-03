// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned, ToTokens};
use syn::{spanned::Spanned, Error, Pat};

use crate::export::{core::ExportedFnData, core::InteropTypeDetail};

/// The name an argument pattern binds, such as `x` for `mut x`.
///
/// An OCaml argument arrives as a raw value under this name and is then
/// converted into a binding with the user's full pattern, so `mut` or `ref`
/// apply only to that binding; they are not valid in the raw parameter's use
/// as an expression.
fn bound_name(pat: &Pat) -> proc_macro2::TokenStream {
    match pat {
        Pat::Ident(pat_ident) => pat_ident.ident.to_token_stream(),
        other => other.to_token_stream(),
    }
}

/// Generate function parameter signature and initialization code for arguments
fn process_function_arguments(
    data: &ExportedFnData,
) -> Result<(Vec<TokenStream>, Vec<TokenStream>), Error> {
    let mut extern_c_fn_params_sig_parts = Vec::new();
    let mut initializations = Vec::new();

    for arg in &data.processed_args {
        let original_pat = &arg.pattern;
        let original_rust_ty = &arg.original_rust_type;

        match &arg.type_detail {
            InteropTypeDetail::Primitive { .. } => {
                let sig_part =
                    quote_spanned! {original_rust_ty.span()=> #original_pat: #original_rust_ty };
                extern_c_fn_params_sig_parts.push(sig_part);
                // No special initialization for primitives
            }
            InteropTypeDetail::OCaml { inner_type, .. }
            | InteropTypeDetail::BoxRoot { inner_type, .. } => {
                let raw_name = bound_name(original_pat);
                let sig_part = quote_spanned! {original_rust_ty.span()=> #raw_name: ::ocaml_interop::RawOCaml };
                extern_c_fn_params_sig_parts.push(sig_part);

                let runtime_arg_pat = &data.runtime_arg_pat;
                let unrooted = quote_spanned! {original_rust_ty.span()=>
                    ::ocaml_interop::OCaml::<#inner_type>::new(#runtime_arg_pat, #raw_name)
                };
                // A `BoxRoot` argument is rooted as soon as it arrives.
                let value = if matches!(arg.type_detail, InteropTypeDetail::BoxRoot { .. }) {
                    quote! { ::ocaml_interop::BoxRoot::new(unsafe { #unrooted }) }
                } else {
                    quote! { unsafe { #unrooted } }
                };
                let init_part = quote_spanned! {original_rust_ty.span()=>
                    let #original_pat : #original_rust_ty = #value;
                };
                initializations.push(init_part);
            }
            InteropTypeDetail::Unit => {
                // This should be caught during parsing
                return Err(Error::new_spanned(
                    original_rust_ty,
                    "Internal error: Unit type encountered for argument in expansion phase.",
                ));
            }
        }
    }

    Ok((extern_c_fn_params_sig_parts, initializations))
}

/// Generate return type signature and expression logic
fn process_return_type(data: &ExportedFnData) -> Result<(TokenStream, TokenStream), Error> {
    let user_return_type_ast = &data.user_return_type_ast;
    let fn_body = &data.original_fn_block;

    match &data.return_interop_detail {
        InteropTypeDetail::Unit => Ok((
            quote_spanned! {user_return_type_ast.span()=> -> ::ocaml_interop::RawOCaml },
            quote_spanned! {fn_body.span()=>
                #fn_body; // Execute for side effects
                ::ocaml_interop::internal::UNIT // Return OCaml's unit
            },
        )),
        InteropTypeDetail::Primitive {
            original_rust_type, ..
        } => {
            let ort_for_sig = original_rust_type.clone();
            Ok((
                quote_spanned! {user_return_type_ast.span()=> -> #ort_for_sig },
                quote_spanned! {fn_body.span()=>
                    let result_from_body: #original_rust_type = #fn_body;
                    result_from_body
                },
            ))
        }
        InteropTypeDetail::OCaml { wrapper_type, .. } => Ok((
            quote_spanned! {user_return_type_ast.span()=> -> ::ocaml_interop::RawOCaml },
            quote_spanned! {fn_body.span()=>
                let result_from_body: #wrapper_type = #fn_body;
                unsafe { result_from_body.raw() } // OCaml<T>.raw() returns RawOCaml
            },
        )),
        InteropTypeDetail::BoxRoot { .. } => {
            // This should have been caught by validation
            Err(Error::new_spanned(
                user_return_type_ast,
                "Internal error: BoxRoot<T> should not be possible as a return type in expansion phase.",
            ))
        }
    }
}

/// The most arguments the OCaml bytecode interpreter passes to a C primitive
/// as separate parameters. A primitive with more receives them as an `argv`
/// array and a count `argn` instead.
const MAX_DIRECT_BYTECODE_ARGS: usize = 5;

/// Process a single argument for bytecode function generation
///
/// The raw argument is named `__ocaml_interop_arg_<index>`. When
/// `from_argv` is set it is read from the `argv` array first; otherwise it is
/// one of the stub's own parameters.
fn process_bytecode_argument(
    p_arg: &crate::export::core::ProcessedArg,
    index: usize,
    from_argv: bool,
) -> Result<(Vec<TokenStream>, TokenStream), Error> {
    let mut preparations = Vec::new();
    let raw_val_ident = format_ident!("__ocaml_interop_arg_{}", index);
    let target_var_ident = match &*p_arg.pattern {
        Pat::Ident(pat_ident) => pat_ident.ident.clone(),
        _ => format_ident!("__ocaml_interop_converted_arg_{}", index),
    };

    if from_argv {
        preparations.push(quote! {
            #[allow(clippy::not_unsafe_ptr_arg_deref)]
            let #raw_val_ident = unsafe { ::core::ptr::read(argv.add(#index)) };
        });
    }

    match &p_arg.type_detail {
        InteropTypeDetail::OCaml { .. } | InteropTypeDetail::BoxRoot { .. } => {
            preparations.push(quote! {
                let #target_var_ident = #raw_val_ident;
            });
        }
        InteropTypeDetail::Primitive { .. } => {
            let conversion_fn_name_str = p_arg.type_detail.get_ocaml_to_rust_fn_name()?;
            let conversion_fn_name = format_ident!("{}", conversion_fn_name_str);
            let conversion_path = p_arg.type_detail.get_conversion_module_path_tokens();
            preparations.push(quote! {
                let #target_var_ident = #conversion_path #conversion_fn_name(#raw_val_ident);
            });
        }
        InteropTypeDetail::Unit => {
            return Err(Error::new_spanned(
                &*p_arg.pattern,
                "Internal error: Unit type encountered for argument in bytecode generation.",
            ));
        }
    }

    Ok((preparations, quote! { #target_var_ident }))
}

/// Checks, in debug builds, that the bytecode function `bytecode_fn_name` was
/// called with `arg_count` arguments (`argn`), and panics otherwise.
pub(crate) fn bytecode_arity_check(bytecode_fn_name: &syn::Ident, arg_count: usize) -> TokenStream {
    quote! {
        if cfg!(debug_assertions) {
            if (argn as usize) != #arg_count {
                panic!("Bytecode function '{}' called with incorrect number of arguments: expected {}, got {}.",
                       stringify!(#bytecode_fn_name), #arg_count, argn);
            }
        }
    }
}

/// Runs an exported function's `logic` under `catch_unwind`. A panic must not
/// unwind into OCaml's C frames, so a caught one is raised in OCaml as an
/// exception instead.
pub(crate) fn catch_panics(logic: TokenStream) -> TokenStream {
    quote! {
        let result = ::std::panic::catch_unwind(::std::panic::AssertUnwindSafe(|| {
            #logic
        }));
        match result {
            Ok(value) => value,
            Err(panic_payload) => {
                unsafe {
                    ::ocaml_interop::internal::process_panic_payload_and_raise_ocaml_exception(panic_payload);
                    // This part should be unreachable as the above function raises an OCaml exception and doesn't return.
                    ::std::unreachable!("process_panic_payload_and_raise_ocaml_exception should not return");
                }
            }
        }
    }
}

/// Generate bytecode version of the function if requested
fn generate_bytecode_function(
    data: &ExportedFnData,
    bytecode_fn_name: &syn::Ident,
) -> Result<TokenStream, Error> {
    let native_fn_name = &data.native_fn_name;
    let visibility = &data.visibility;
    let arg_count = data.processed_args.len();

    let mut bytecode_arg_preparations = Vec::new();
    let mut native_call_args_for_bytecode = Vec::new();

    // The bytecode interpreter passes up to MAX_DIRECT_BYTECODE_ARGS
    // arguments to a primitive directly, and more as an array with a count.
    let direct = arg_count <= MAX_DIRECT_BYTECODE_ARGS;

    for (i, p_arg) in data.processed_args.iter().enumerate() {
        let (mut preps, arg) = process_bytecode_argument(p_arg, i, !direct)?;
        bytecode_arg_preparations.append(&mut preps);
        native_call_args_for_bytecode.push(arg);
    }

    let return_conversion_logic = if data.return_interop_detail.is_primitive() {
        let alloc_fn_name_str = data.return_interop_detail.get_rust_to_ocaml_fn_name()?;
        let alloc_fn_name = format_ident!("{}", alloc_fn_name_str);
        let conversion_path = data
            .return_interop_detail
            .get_conversion_module_path_tokens();
        quote! { #conversion_path #alloc_fn_name(result) }
    } else {
        quote! { result }
    };

    let (params, arity_check) = if direct {
        let params = (0..arg_count).map(|index| {
            let raw_val_ident = format_ident!("__ocaml_interop_arg_{}", index);
            quote! { #raw_val_ident: ::ocaml_interop::RawOCaml }
        });
        (quote! { #(#params),* }, quote! {})
    } else {
        (
            quote! {
                argv: *mut ::ocaml_interop::RawOCaml,
                argn: ::std::os::raw::c_int
            },
            bytecode_arity_check(bytecode_fn_name, arg_count),
        )
    };

    Ok(quote! {
        #[no_mangle]
        #visibility extern "C" fn #bytecode_fn_name(#params) -> ::ocaml_interop::RawOCaml {
            #(#bytecode_arg_preparations)*

            #arity_check

            let result = #native_fn_name(#(#native_call_args_for_bytecode),*);
            #return_conversion_logic
        }
    })
}

/// Main entry point for generating export function code
pub(crate) fn expand_function_from_data(data: &ExportedFnData) -> Result<TokenStream, Error> {
    // Step 1: Generate runtime handle recovery code
    let runtime_arg_pat = &data.runtime_arg_pat;
    let runtime_arg_ty = &data.runtime_arg_ty;
    // The handle is borrowed from a local that lives until the end of the
    // generated body, so neither it nor the unrooted arguments borrowed from
    // it can be stored past the call.
    let runtime_handle_recovery = if data.noalloc {
        quote! {
            let __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::ExportRuntime::recover() };
            let #runtime_arg_pat : #runtime_arg_ty = &__ocaml_interop_runtime;
        }
    } else {
        quote! {
            let mut __ocaml_interop_runtime = unsafe { ::ocaml_interop::internal::ExportRuntime::recover() };
            let #runtime_arg_pat : #runtime_arg_ty = &mut __ocaml_interop_runtime;
        }
    };

    // Step 2: Process function arguments
    let (extern_c_fn_params_sig_parts, initializations) = process_function_arguments(data)?;

    // Step 3: Process return type
    let (extern_c_return_type_sig, final_return_expression_logic) = process_return_type(data)?;

    // Step 4: Build the main logic block
    let main_logic_block = quote! {
        #runtime_handle_recovery
        #(#initializations)*
        #final_return_expression_logic
    };

    // Step 5: Apply panic handling if needed
    let final_panic_handled_logic = if data.noalloc || data.no_panic_catch {
        main_logic_block.clone() // No panic catching
    } else {
        catch_panics(main_logic_block)
    };

    // Step 6: Generate the native function implementation
    let visibility = &data.visibility;
    let native_fn_name = &data.native_fn_name;
    let native_fn_impl = quote! {
        #[no_mangle]
        #visibility extern "C" fn #native_fn_name(#(#extern_c_fn_params_sig_parts),*) #extern_c_return_type_sig {
            #final_panic_handled_logic
        }
    };

    // Step 7: Build result collection, starting with the native function
    let mut all_generated_code = vec![native_fn_impl];

    // Step 8: Generate bytecode function if needed
    if let Some(bytecode_fn_name) = &data.bytecode_fn_name_opt {
        let bytecode_fn_impl = generate_bytecode_function(data, bytecode_fn_name)?;
        all_generated_code.push(bytecode_fn_impl);
    }

    Ok(quote! { #(#all_generated_code)* })
}
