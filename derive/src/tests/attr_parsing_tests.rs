//! Tests for reading `#[ocaml(...)]` attributes.

use crate::common::attr_parsing::OCamlAttributes;
use syn::{parse_quote, Attribute};

/// Settings split across several `#[ocaml(...)]` attributes are all read, not
/// just those in the first one.
#[test]
fn test_reads_every_ocaml_attribute() {
    let attrs: Vec<Attribute> = vec![
        parse_quote! { #[ocaml(tag = "renamed")] },
        parse_quote! { #[doc = "Not an ocaml attribute."] },
        parse_quote! { #[ocaml(polymorphic_variant)] },
        parse_quote! { #[ocaml(as_ = "OCamlInt", name = "other")] },
    ];
    let parsed = OCamlAttributes::from_attrs(&attrs).expect("valid attributes");

    assert_eq!(parsed.get_tag().as_deref(), Some("renamed"));
    assert!(parsed.is_polymorphic_variant());
    assert_eq!(parsed.as_.as_deref(), Some("OCamlInt"));
    assert_eq!(parsed.name.as_deref(), Some("other"));
}

/// An unknown setting in a later `#[ocaml(...)]` attribute is reported rather
/// than ignored.
#[test]
fn test_rejects_unknown_setting_in_later_attribute() {
    let attrs: Vec<Attribute> = vec![
        parse_quote! { #[ocaml(tag = "renamed")] },
        parse_quote! { #[ocaml(not_a_setting)] },
    ];
    assert!(OCamlAttributes::from_attrs(&attrs).is_err());
}

#[test]
fn test_repeated_ocaml_attribute_is_an_error() {
    let repeated: [Vec<syn::Attribute>; 4] = [
        vec![parse_quote!(#[ocaml(name = "a", name = "b")])],
        vec![
            parse_quote!(#[ocaml(as_ = "A")]),
            parse_quote!(#[ocaml(as_ = "A")]),
        ],
        vec![parse_quote!(#[ocaml(tag = "a", as_ = "A", tag = "b")])],
        vec![parse_quote!(#[ocaml(transparent, transparent)])],
    ];
    for attrs in repeated {
        let message = OCamlAttributes::from_attrs(&attrs).unwrap_err().to_string();
        assert!(message.contains("more than once"), "{message}");
    }
}
