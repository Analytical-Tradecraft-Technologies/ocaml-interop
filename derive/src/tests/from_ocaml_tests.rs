// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

#[cfg(test)]
mod tests {
    use crate::common::parsing::{parse_input, EnumKind, VariantKind};
    use crate::from_ocaml::codegen::expand_from_ocaml;
    use crate::tests::expected::{
        are_floats, expected_tag_hash, float_record_flag, transparent_user_id,
    };
    use pretty_assertions::assert_eq;
    use proc_macro2::TokenStream;
    use quote::{format_ident, quote};
    use syn::parse_quote;

    /// One case of a polymorphic enum whose cases all carry a payload: its Rust
    /// name, its OCaml tag, the statement binding its payload, and the
    /// expression building the Rust value from that binding.
    struct PayloadCase {
        variant: &'static str,
        tag: &'static str,
        binding: TokenStream,
        construction: TokenStream,
    }

    /// A case whose payload is one value of Rust type `field_type`, read from
    /// the variant's payload field into `binding`.
    fn single_payload_case(
        variant: &'static str,
        tag: &'static str,
        binding: &str,
        field_type: TokenStream,
        construction: TokenStream,
    ) -> PayloadCase {
        let binding = format_ident!("{binding}");
        PayloadCase {
            variant,
            tag,
            binding: quote! {
                let #binding = unsafe { v.field::< <#field_type as ::ocaml_interop::DefaultOCamlMapping>::OCamlType >(1).to_rust() };
            },
            construction,
        }
    }

    /// The `FromOCaml` impl the derive generates for a polymorphic enum `ty`
    /// (with impl generics `generics`) whose cases all carry a payload.
    /// `type_text` is how the type is written in the generated panic messages.
    fn expected_payload_only_polymorphic_impl(
        generics: TokenStream,
        ty: TokenStream,
        type_text: &str,
        cases: &[PayloadCase],
    ) -> TokenStream {
        let no_unit = format!(
            "Unexpected unit variant encountered when converting OCaml<{type_text}> to {type_text}. This enum has no unit variants."
        );
        let unknown =
            format!("Unknown block polymorphic variant tag when converting OCaml<{type_text}> to {type_text}");
        let invalid = format!(
            "Invalid OCaml value when converting OCaml<{type_text}> to {type_text}: expected a polymorphic variant"
        );
        let tag_bindings = cases.iter().map(|case| {
            let name = format_ident!("__ocaml_interop_tag_{}", case.variant);
            let hash = expected_tag_hash(case.tag);
            quote! {
                #[allow(non_snake_case)]
                let #name = #hash;
            }
        });
        let checks = cases.iter().enumerate().map(|(index, case)| {
            let keyword = if index == 0 {
                quote! { if }
            } else {
                quote! { else if }
            };
            let name = format_ident!("__ocaml_interop_tag_{}", case.variant);
            let (binding, construction) = (&case.binding, &case.construction);
            quote! {
                #keyword unsafe { v.field::<::ocaml_interop::OCamlInt>(0).raw() } == #name {
                    #binding
                    return #construction;
                }
            }
        });
        quote! {
            unsafe impl #generics ::ocaml_interop::FromOCaml<#ty> for #ty {
                fn from_ocaml(v: ::ocaml_interop::OCaml<#ty>) -> Self {
                    if v.is_long() {
                        panic!(#no_unit);
                    }
                    else if v.is_block_sized(2) && v.tag_value() == ::ocaml_interop::internal::tag::TAG_POLYMORPHIC_VARIANT {
                        #(#tag_bindings)*
                        #(#checks)* else {
                            panic!(#unknown);
                        }
                    }
                    else {
                        panic!(#invalid);
                    }
                }
            }
        }
    }

    /// Expected reads for a pair of fields that each need a boxed value.
    fn assert_boxed_record(
        input: TokenStream,
        generics: TokenStream,
        ty: TokenStream,
        bounds: TokenStream,
        types: &[TokenStream; 2],
        constructor: TokenStream,
    ) {
        let are_floats = are_floats(types);
        let flag = float_record_flag(&are_floats);
        let [first, second] = types;
        let expected = quote! {
            unsafe impl #generics ::ocaml_interop::FromOCaml<#ty> for #ty #bounds {
                fn from_ocaml(v: ::ocaml_interop::OCaml<#ty>) -> Self {
                    unsafe {
                        #flag
                        let rust_field_0 = if is_float_record {
                            ::ocaml_interop::internal::boxed_float_record_field::<_, #first>(v, 0).to_rust()
                        } else {
                            v.field::<#first>(0).to_rust()
                        };
                        let rust_field_1 = if is_float_record {
                            ::ocaml_interop::internal::boxed_float_record_field::<_, #second>(v, 1).to_rust()
                        } else {
                            v.field::<#second>(1).to_rust()
                        };
                        #constructor
                    }
                }
            }

            impl #generics ::ocaml_interop::internal::KnownRecord<::ocaml_interop::internal::direction::FromOCaml> for #ty #bounds {
                const IS_FLOAT_RECORD: bool = #are_floats;
            }
        };
        let actual = expand_from_ocaml(input).unwrap();
        assert_eq!(actual.to_string(), expected.to_string());
    }

    #[test]
    fn test_regular_enum() {
        let input_enum = quote! {
            enum MyEnum {
                A,
                B(i32),
                C { val: String },
            }
        };

        let derive_input = syn::parse2(input_enum.clone()).unwrap();
        let type_rep = parse_input(derive_input).unwrap();

        // Check that the enum is parsed correctly
        match &type_rep.data {
            crate::common::parsing::TypeRepData::Enum { variants, kind } => {
                assert_eq!(variants.len(), 3, "Should have 3 variants");
                assert_eq!(*kind, EnumKind::Regular, "Should be a regular enum");

                // Check variant A: Unit variant
                assert_eq!(variants[0].ident.to_string(), "A");
                assert_eq!(variants[0].kind, VariantKind::Unit);

                // Check variant B: Tuple variant
                assert_eq!(variants[1].ident.to_string(), "B");
                assert_eq!(variants[1].kind, VariantKind::Tuple);
                assert_eq!(variants[1].fields.len(), 1);

                // Check variant C: Struct variant
                assert_eq!(variants[2].ident.to_string(), "C");
                assert_eq!(variants[2].kind, VariantKind::Struct);
                assert_eq!(variants[2].fields.len(), 1);
                assert_eq!(
                    variants[2].fields[0].ident.as_ref().unwrap().to_string(),
                    "val"
                );
            }
            _ => panic!("Expected enum type"),
        }

        // Check that it expands correctly
        let actual_impl_result = expand_from_ocaml(input_enum);
        assert!(
            actual_impl_result.is_ok(),
            "expand_from_ocaml failed for regular enum: {:?}",
            actual_impl_result.err().map(|e| e.to_string())
        );

        // Extract the implementation
        let actual_impl = actual_impl_result.unwrap();

        // Check that it contains the key parts we expect
        let actual_impl_str = actual_impl.to_string();
        assert!(
            actual_impl_str.contains("unsafe impl :: ocaml_interop :: FromOCaml < MyEnum >"),
            "Should generate FromOCaml impl"
        );
        assert!(
            actual_impl_str.contains("Self :: A"),
            "Should handle A variant"
        );
        assert!(
            actual_impl_str.contains("Self :: B"),
            "Should handle B variant"
        );
        assert!(
            actual_impl_str.contains("Self :: C"),
            "Should handle C variant"
        );
    }

    #[test]
    fn test_polymorphic_enum() {
        let input_enum = quote! {
            #[ocaml(polymorphic_variant)]
            enum MyPolyEnum {
                Unit,
                WithPayload(i32),
            }
        };

        let derive_input = syn::parse2(input_enum.clone()).unwrap();
        let type_rep = parse_input(derive_input).unwrap();

        // Check that the enum is parsed correctly
        match &type_rep.data {
            crate::common::parsing::TypeRepData::Enum { variants, kind } => {
                assert_eq!(variants.len(), 2, "Should have 2 variants");
                assert_eq!(*kind, EnumKind::Polymorphic, "Should be a polymorphic enum");

                // Check variant Unit: Unit variant
                assert_eq!(variants[0].ident.to_string(), "Unit");
                assert_eq!(variants[0].kind, VariantKind::Unit);

                // Check variant WithPayload: Tuple variant
                assert_eq!(variants[1].ident.to_string(), "WithPayload");
                assert_eq!(variants[1].kind, VariantKind::Tuple);
                assert_eq!(variants[1].fields.len(), 1);
            }
            _ => panic!("Expected enum type"),
        }

        // Check that it expands correctly
        let actual_impl_result = expand_from_ocaml(input_enum);
        assert!(
            actual_impl_result.is_ok(),
            "expand_from_ocaml failed for polymorphic enum: {:?}",
            actual_impl_result.err().map(|e| e.to_string())
        );

        // Extract the implementation
        let actual_impl = actual_impl_result.unwrap();

        // Check that it contains the key parts we expect
        let actual_impl_str = actual_impl.to_string();
        assert!(
            actual_impl_str.contains("unsafe impl :: ocaml_interop :: FromOCaml < MyPolyEnum >"),
            "Should generate FromOCaml impl"
        );
        assert!(
            actual_impl_str.contains("Self :: Unit"),
            "Should handle Unit variant"
        );
        assert!(
            actual_impl_str.contains("Self :: WithPayload"),
            "Should handle WithPayload variant"
        );
        assert!(
            actual_impl_str.contains("caml_hash_variant"),
            "Should use caml_hash_variant for polymorphic variants"
        );
    }

    #[test]
    fn test_struct_full_expansion() {
        let input = parse_quote! {
            struct Point {
                x: f64,
                y: f64,
            }
        };

        let types = [
            quote! { <f64 as :: ocaml_interop :: DefaultOCamlMapping>::OCamlType },
            quote! { <f64 as :: ocaml_interop :: DefaultOCamlMapping>::OCamlType },
        ];
        let are_floats = are_floats(&types);
        let flag = float_record_flag(&are_floats);
        let expected = quote! {
            unsafe impl :: ocaml_interop :: FromOCaml < Point > for Point {
                fn from_ocaml(v: :: ocaml_interop :: OCaml < Point >) -> Self {
                    unsafe {
                        #flag
                        let rust_field_0 = if is_float_record {
                            ::ocaml_interop::internal::float_record_field(v, 0)
                        } else {
                            v.field::< <f64 as :: ocaml_interop :: DefaultOCamlMapping>::OCamlType >(0).to_rust()
                        };
                        let rust_field_1 = if is_float_record {
                            ::ocaml_interop::internal::float_record_field(v, 1)
                        } else {
                            v.field::< <f64 as :: ocaml_interop :: DefaultOCamlMapping>::OCamlType >(1).to_rust()
                        };
                        Self {
                            x: rust_field_0,
                            y: rust_field_1
                        }
                    }
                }
            }

            impl ::ocaml_interop::internal::KnownRecord<::ocaml_interop::internal::direction::FromOCaml> for Point {
                const IS_FLOAT_RECORD: bool = #are_floats;
            }
        };

        let actual = expand_from_ocaml(input).unwrap();
        assert_eq!(actual.to_string(), expected.to_string());
    }

    #[test]
    fn test_tuple_struct_full_expansion() {
        let input = parse_quote! {
            struct Pair(String, #[ocaml(as_ = "OCamlInt")] i32);
        };

        let expected = quote! {
            unsafe impl ::ocaml_interop::FromOCaml<Pair> for Pair {
                fn from_ocaml(v: ::ocaml_interop::OCaml<Pair>) -> Self {
                    unsafe {
                        let rust_field_0 = v.field::< <String as ::ocaml_interop::DefaultOCamlMapping>::OCamlType >(0).to_rust();
                        let rust_field_1 = v.field::<OCamlInt>(1).to_rust();
                        Self(rust_field_0, rust_field_1)
                    }
                }
            }

            impl ::ocaml_interop::internal::KnownRecord<::ocaml_interop::internal::direction::FromOCaml> for Pair {
                const IS_FLOAT_RECORD: bool = false;
            }
        };

        let actual = expand_from_ocaml(input).unwrap();
        assert_eq!(actual.to_string(), expected.to_string());
    }

    #[test]
    fn test_transparent_tuple_struct_full_expansion() {
        let expected = quote! {
            unsafe impl ::ocaml_interop::FromOCaml<UserId> for UserId {
                fn from_ocaml(v: ::ocaml_interop::OCaml<UserId>) -> Self {
                    ::ocaml_interop::internal::check_alias::<Self>();
                    let field: ::ocaml_interop::OCaml<OCamlInt> = unsafe { v.cast() };
                    Self(field.to_rust())
                }
            }
        };

        let actual = expand_from_ocaml(transparent_user_id()).unwrap();
        assert_eq!(actual.to_string(), expected.to_string());
    }

    #[test]
    fn test_struct_with_type_annotations_full_expansion() {
        let input = parse_quote! {
            struct CustomType {
                #[ocaml(as_ = "OCamlInt")]
                count: i32,
                name: String,
            }
        };

        let types = [
            quote! { OCamlInt },
            quote! { <String as ::ocaml_interop::DefaultOCamlMapping>::OCamlType },
        ];
        assert_boxed_record(
            input,
            quote! {},
            quote! { CustomType },
            quote! {},
            &types,
            quote! { Self { count: rust_field_0, name: rust_field_1 } },
        );
    }

    #[test]
    fn test_unit_enum_full_expansion() {
        let input = parse_quote! {
            enum Color {
                Red,
                Green,
                Blue,
            }
        };

        let expected = quote! {
            unsafe impl :: ocaml_interop :: FromOCaml < Color > for Color {
                fn from_ocaml(v: :: ocaml_interop :: OCaml < Color >) -> Self {
                    if v.is_long() {
                        // Handle unit variants
                        let value = unsafe { :: ocaml_interop :: internal :: int_val(v.raw()) };
                        match value {
                            0 => Self::Red,
                            1 => Self::Green,
                            2 => Self::Blue,
                            tag => panic!("Unknown unit variant value: {}", tag),
                        }
                    } else {
                        // This branch would handle block variants, but Color has none
                        panic!("Expected long value for unit-only enum");
                    }
                }
            }
        };

        let actual = expand_from_ocaml(input).unwrap();
        assert_eq!(actual.to_string(), expected.to_string());
    }

    #[test]
    fn test_mixed_enum_full_expansion() {
        let input = parse_quote! {
            enum ExtendedColor {
                Red,
                Green,
                Blue,
                RGB(i64, i64, i64),
            }
        };

        let expected = quote! {
            unsafe impl :: ocaml_interop :: FromOCaml < ExtendedColor > for ExtendedColor {
                fn from_ocaml(v: :: ocaml_interop :: OCaml < ExtendedColor >) -> Self {
                    if v.is_long() {
                        // Integer value (unit variant).
                        let value = unsafe { :: ocaml_interop :: internal :: int_val(v.raw()) };
                        match value {
                            0 => Self::Red,
                            1 => Self::Green,
                            2 => Self::Blue,
                            tag => panic!("Unknown unit variant value: {}", tag),
                        }
                    } else {
                        // Block value (variant with payload)
                        match v.tag_value() {
                            0 => {
                                let field0 = unsafe { v.field :: < < i64 as :: ocaml_interop :: DefaultOCamlMapping > :: OCamlType >(0).to_rust() };
                                let field1 = unsafe { v.field :: < < i64 as :: ocaml_interop :: DefaultOCamlMapping > :: OCamlType >(1).to_rust() };
                                let field2 = unsafe { v.field :: < < i64 as :: ocaml_interop :: DefaultOCamlMapping > :: OCamlType >(2).to_rust() };
                                Self::RGB(field0, field1, field2)
                            }
                            tag => panic!("Unknown block variant tag: {}", tag),
                        }
                    }
                }
            }
        };

        let actual = expand_from_ocaml(input).unwrap();
        assert_eq!(actual.to_string(), expected.to_string());
    }

    #[test]
    fn test_polymorphic_movement_enum_full_expansion() {
        let input = parse_quote! {
            #[ocaml(polymorphic_variant)]
            enum Movement {
                Step {
                    #[ocaml(as_ = "OCamlInt")]
                    count: i32
                },
                RotateLeft,
                RotateRight,
                SaveLogMessage {
                    filename: String,
                    message: String
                }
            }
        };

        let tag_rotateleft = expected_tag_hash("RotateLeft");
        let tag_rotateright = expected_tag_hash("RotateRight");
        let tag_step = expected_tag_hash("Step");
        let tag_savelogmessage = expected_tag_hash("SaveLogMessage");
        let expected = quote! {
            unsafe impl :: ocaml_interop :: FromOCaml < Movement > for Movement {
                fn from_ocaml(v: :: ocaml_interop :: OCaml < Movement >) -> Self {
                    // First check if it's a long value (unit variant)
                    if v.is_long() {
                        // Compute hashes for unit variants
                        #[allow(non_snake_case)]
                        let __ocaml_interop_tag_RotateLeft = #tag_rotateleft;

                        #[allow(non_snake_case)]
                        let __ocaml_interop_tag_RotateRight = #tag_rotateright;

                        // Compare with raw value
                        let raw_val = unsafe { v.raw() };
                        if raw_val == __ocaml_interop_tag_RotateLeft {
                            return Self::RotateLeft;
                        } else if raw_val == __ocaml_interop_tag_RotateRight {
                            return Self::RotateRight;
                        } else {
                            panic!("Unknown unit polymorphic variant when converting OCaml<Movement> to Movement");
                        }
                    }
                    // Then check if it's the right kind of block for variants with payload
                    else if v.is_block_sized(2) && v.tag_value() == ::ocaml_interop::internal::tag::TAG_POLYMORPHIC_VARIANT {
                        // Compute hash for block variant
                        #[allow(non_snake_case)]
                        let __ocaml_interop_tag_Step = #tag_step;
                        #[allow(non_snake_case)]
                        let __ocaml_interop_tag_SaveLogMessage = #tag_savelogmessage;

                        // Compare tag field with expected hash
                        if unsafe { v.field::<::ocaml_interop::OCamlInt>(0).raw() } == __ocaml_interop_tag_Step {
                            let field0 = unsafe { v.field::<OCamlInt>(1).to_rust() };
                            return Self::Step { count: field0 };
                        } else if unsafe { v.field::<::ocaml_interop::OCamlInt>(0).raw() } == __ocaml_interop_tag_SaveLogMessage {
                            let payload = unsafe { v.field::<()>(1) };
                            let field0 = unsafe { payload.field::< <String as ::ocaml_interop::DefaultOCamlMapping>::OCamlType >(0).to_rust() };
                            let field1 = unsafe { payload.field::< <String as ::ocaml_interop::DefaultOCamlMapping>::OCamlType >(1).to_rust() };
                            return Self::SaveLogMessage { filename: field0, message: field1 };
                        } else {
                            panic!("Unknown block polymorphic variant tag when converting OCaml<Movement> to Movement");
                        }
                    }
                    else {
                        panic!("Invalid OCaml value when converting OCaml<Movement> to Movement: expected a polymorphic variant");
                    }
                }
            }
        };

        let actual = expand_from_ocaml(input).unwrap();
        assert_eq!(actual.to_string(), expected.to_string());
    }

    #[test]
    fn test_unit_struct_full_expansion() {
        let input = parse_quote! {
            struct EmptyStruct;
        };

        let expected = quote! {
            unsafe impl :: ocaml_interop :: FromOCaml < EmptyStruct > for EmptyStruct {
                fn from_ocaml(v: :: ocaml_interop :: OCaml < EmptyStruct >) -> Self {
                    unsafe {
                        Self { }
                    }
                }
            }
        };

        let actual = expand_from_ocaml(input).unwrap();
        assert_eq!(actual.to_string(), expected.to_string());
    }

    #[test]
    fn test_empty_enum_is_rejected() {
        let input = parse_quote! {
            enum EmptyEnum {}
        };

        // The empty enum should be rejected during validation
        let result = expand_from_ocaml(input);
        assert!(result.is_err(), "Empty enum should be rejected");

        // Check that the error message mentions empty enums not being supported
        let err_msg = result.unwrap_err().to_string();
        assert!(
            err_msg.contains("Empty enums are not supported"),
            "Error message should mention that empty enums are not supported, got: {}",
            err_msg
        );
    }

    #[test]
    fn test_struct_with_lifetime_param() {
        let input = parse_quote! {
            struct Reference<'a> {
                data: &'a str,
                count: i32,
            }
        };

        let types = [
            quote! { <&'a str as ::ocaml_interop::DefaultOCamlMapping>::OCamlType },
            quote! { <i32 as ::ocaml_interop::DefaultOCamlMapping>::OCamlType },
        ];
        assert_boxed_record(
            input,
            quote! { <'a> },
            quote! { Reference<'a> },
            quote! {},
            &types,
            quote! { Self { data: rust_field_0, count: rust_field_1 } },
        );
    }

    #[test]
    fn test_struct_with_type_params_and_constraints() {
        let input = parse_quote! {
            struct GenericData<T, U>
            where
                T: Clone + Default,
                U: AsRef<str> + 'static
            {
                primary: T,
                secondary: U,
            }
        };

        let types = [
            quote! { <T as ::ocaml_interop::DefaultOCamlMapping>::OCamlType },
            quote! { <U as ::ocaml_interop::DefaultOCamlMapping>::OCamlType },
        ];
        assert_boxed_record(
            input,
            quote! { <T, U> },
            quote! { GenericData<T, U> },
            quote! { where T: Clone + Default, U: AsRef<str> + 'static },
            &types,
            quote! { Self { primary: rust_field_0, secondary: rust_field_1 } },
        );
    }

    #[test]
    fn test_struct_with_nested_generic_types() {
        let input = parse_quote! {
            struct Container<T> {
                items: Vec<Option<T>>,
                count: usize,
            }
        };

        let types = [
            quote! { <Vec<Option<T> > as ::ocaml_interop::DefaultOCamlMapping>::OCamlType },
            quote! { <usize as ::ocaml_interop::DefaultOCamlMapping>::OCamlType },
        ];
        assert_boxed_record(
            input,
            quote! { <T> },
            quote! { Container<T> },
            quote! {},
            &types,
            quote! { Self { items: rust_field_0, count: rust_field_1 } },
        );
    }

    #[test]
    fn test_polymorphic_enum_with_type_param() {
        let input = parse_quote! {
            #[ocaml(polymorphic_variant)]
            enum Result<T, E> {
                Ok(T),
                Err(E)
            }
        };

        let expected = expected_payload_only_polymorphic_impl(
            quote! { <T, E> },
            quote! { Result<T, E> },
            "Result<T, E>",
            &[
                single_payload_case(
                    "Ok",
                    "Ok",
                    "field0",
                    quote! { T },
                    quote! { Self::Ok(field0) },
                ),
                single_payload_case(
                    "Err",
                    "Err",
                    "field0",
                    quote! { E },
                    quote! { Self::Err(field0) },
                ),
            ],
        );

        let actual = expand_from_ocaml(input).unwrap();
        assert_eq!(actual.to_string(), expected.to_string());
    }

    #[test]
    fn test_polymorphic_enum_with_custom_tags() {
        let input = parse_quote! {
            #[ocaml(polymorphic_variant)]
            enum CustomTagged {
                #[ocaml(tag = "success")]
                Success(String),
                #[ocaml(tag = "error")]
                Error { message: String }
            }
        };

        let expected = expected_payload_only_polymorphic_impl(
            quote! {},
            quote! { CustomTagged },
            "CustomTagged",
            &[
                single_payload_case(
                    "Success",
                    "success",
                    "field0",
                    quote! { String },
                    quote! { Self::Success(field0) },
                ),
                single_payload_case(
                    "Error",
                    "error",
                    "field0",
                    quote! { String },
                    quote! { Self::Error { message: field0 } },
                ),
            ],
        );

        let actual = expand_from_ocaml(input).unwrap();
        assert_eq!(actual.to_string(), expected.to_string());
    }
}
