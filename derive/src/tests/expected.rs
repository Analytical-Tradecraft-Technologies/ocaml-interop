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
    quote! {{
        const TAG_HASH: ::ocaml_interop::RawOCaml = ::ocaml_interop::internal::hash_variant(#tag);
        TAG_HASH
    }}
}

pub fn assert_contains_all(expanded: &str, fragments: &[&str]) {
    for fragment in fragments {
        assert!(
            expanded.contains(fragment),
            "missing {fragment} in {expanded}"
        );
    }
}
