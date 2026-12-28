// SPDX-License-Identifier: MIT

//! Common fragments of the expected derive expansions.

use proc_macro2::TokenStream;
use quote::quote;

pub fn are_floats(ocaml_types: &[TokenStream]) -> TokenStream {
    let is_float = ocaml_types
        .iter()
        .map(|ty| quote! { ::ocaml_interop::internal::FieldType::<#ty>::IS_FLOAT });
    quote! { #(#is_float)&&* }
}

pub fn float_record_flag(are_floats: &TokenStream) -> TokenStream {
    quote! {
        let is_float_record = {
            #[allow(unused_imports)]
            use ::ocaml_interop::internal::NonFloatFieldType as _;
            #are_floats
        };
    }
}

/// Check the exact hash expression independently of the production generator.
pub fn expected_tag_hash(tag: &str) -> TokenStream {
    let terminated = format!("{tag}\0");
    quote! {{
        static mut TAG_HASH: ::ocaml_interop::RawOCaml = 0;
        static INIT_TAG_HASH: ::std::sync::Once = ::std::sync::Once::new();
        unsafe {
            INIT_TAG_HASH.call_once(|| {
                TAG_HASH = ::ocaml_interop::internal::caml_hash_variant(#terminated.as_ptr());
            });
            TAG_HASH
        }
    }}
}
