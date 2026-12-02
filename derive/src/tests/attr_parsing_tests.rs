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
    assert_eq!(parsed.get_name().as_deref(), Some("other"));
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
