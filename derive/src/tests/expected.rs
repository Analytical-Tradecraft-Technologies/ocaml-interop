// SPDX-License-Identifier: MIT

//! Common fragments of the expected derive expansions.

use proc_macro2::TokenStream;
use quote::quote;

pub fn transparent_user_id() -> TokenStream {
    quote! {
        #[ocaml(transparent)]
        struct UserId(#[ocaml(as_ = "OCamlInt")] i32);
    }
}

pub fn are_floats(ocaml_types: &[TokenStream]) -> TokenStream {
    let is_float = ocaml_types
        .iter()
        .map(|ty| quote! { ::ocaml_interop::internal::is_float!(#ty) });
    quote! { #(#is_float)&&* }
}

pub fn float_record_flag(are_floats: &TokenStream) -> TokenStream {
    quote! { let is_float_record = const { #are_floats }; }
}

/// Check the exact hash expression independently of the production generator.
pub fn expected_tag_hash(tag: &str) -> TokenStream {
    let terminated = format!("{tag}\0");
    let hash = quote! { ::ocaml_interop::internal::caml_hash_variant(#terminated.as_ptr()) };
    quote! {{
        static mut TAG_HASH: ::ocaml_interop::RawOCaml = 0;
        static INIT_TAG_HASH: ::std::sync::Once = ::std::sync::Once::new();
        unsafe {
            INIT_TAG_HASH.call_once(|| {
                TAG_HASH = #hash;
            });
            TAG_HASH
        }
    }}
}
