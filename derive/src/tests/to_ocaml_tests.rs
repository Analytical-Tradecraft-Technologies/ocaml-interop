// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

use crate::tests::expected::{
    are_floats, expected_tag_hash, float_record_flag, transparent_user_id,
};
use crate::to_ocaml::codegen::expand_to_ocaml;
use pretty_assertions::assert_eq;
use proc_macro2::TokenStream;
use quote::{format_ident, quote};

fn single_block_variant(tag: u8, ty: TokenStream) -> TokenStream {
    let tag = proc_macro2::Literal::u8_unsuffixed(tag);
    quote! {
        let block_root: ::ocaml_interop::BoxRoot<()> = ::ocaml_interop::BoxRoot::new(unsafe {
            ::ocaml_interop::OCaml::new(cr, ::ocaml_interop::internal::caml_alloc(1usize, #tag))
        });
        let ocaml_field0: ::ocaml_interop::OCaml<#ty> = field0.to_ocaml(cr);
        unsafe {
            ::ocaml_interop::internal::store_field(block_root.get_raw(), 0usize, ocaml_field0.raw());
        }
        unsafe { ::ocaml_interop::OCaml::new(cr, block_root.get_raw()) }
    }
}

/// Snapshot the allocation, ordered writes, and final read of a named record.
fn record_body(names: &[&str], types: &[TokenStream]) -> TokenStream {
    let flag = float_record_flag(&are_floats(types));
    assert_eq!(names.len(), types.len());
    let count = names.len();
    let writes = names
        .iter()
        .zip(types)
        .enumerate()
        .map(|(index, (name, ty))| {
            let field = format_ident!("{name}");
            let value = format_ident!("field_{name}_ocaml");
            quote! {
                if is_float_record {
                    unsafe {
                        self.#field.__ocaml_interop_store_float_record_field(
                            cr, &record_root, #index, ::core::marker::PhantomData::<#ty>,
                        );
                    }
                } else {
                    let #value: ::ocaml_interop::OCaml<#ty> = self.#field.to_ocaml(cr);
                    unsafe {
                        ::ocaml_interop::internal::store_field(record_root.get_raw(), #index, #value.raw());
                    }
                }
            }
        });
    quote! {
        #flag
        let record_root: ::ocaml_interop::BoxRoot<()> = unsafe {
            ::ocaml_interop::internal::alloc_record(cr, #count, is_float_record)
        };
        #(#writes)*
        unsafe { ::ocaml_interop::OCaml::new(cr, record_root.get_raw()) }
    }
}

#[test]
fn test_to_ocaml_simple_struct_placeholder() {
    let input_struct = quote! {
        struct MySimpleStruct {
            #[ocaml(as_ = "OCamlInt")]
            a: i32,
            b: String, // Will use DefaultOCamlMapping
            c: i64,    // Will use DefaultOCamlMapping
        }
    };
    let types = [
        quote! { OCamlInt },
        quote! { <String as ::ocaml_interop::DefaultOCamlMapping>::OCamlType },
        quote! { <i64 as ::ocaml_interop::DefaultOCamlMapping>::OCamlType },
    ];
    let are_floats = are_floats(&types);
    let body = record_body(&["a", "b", "c"], &types);
    let expected_impl = quote! {
        unsafe impl ::ocaml_interop::ToOCaml<MySimpleStruct> for MySimpleStruct {
            fn to_ocaml<'ocaml_interop_gc>(
                &self,
                cr: &'ocaml_interop_gc mut ::ocaml_interop::OCamlRuntime
            ) -> ::ocaml_interop::OCaml<'ocaml_interop_gc, MySimpleStruct> {
                #body
            }
        }

        impl ::ocaml_interop::internal::KnownRecord<::ocaml_interop::internal::direction::ToOCaml> for MySimpleStruct {
            const IS_FLOAT_RECORD: bool = #are_floats;
        }
    };

    let actual_impl_result = expand_to_ocaml(input_struct);
    assert!(
        actual_impl_result.is_ok(),
        "expand_to_ocaml failed for simple struct: {:?}",
        actual_impl_result.err().map(|e| e.to_string())
    );
    let actual_impl = actual_impl_result.unwrap();

    assert_eq!(actual_impl.to_string(), expected_impl.to_string());
}

#[test]
fn test_to_ocaml_simple_enum() {
    let input_enum = quote! {
        enum MySimpleEnum {
            A,
            B(i32), // Will use DefaultOCamlMapping for i32
            C { val: String }, // Will use DefaultOCamlMapping for String
            D,
        }
    };
    let b_body = single_block_variant(
        0,
        quote! { <i32 as ::ocaml_interop::DefaultOCamlMapping>::OCamlType },
    );
    let c_body = single_block_variant(
        1,
        quote! { <String as ::ocaml_interop::DefaultOCamlMapping>::OCamlType },
    );
    let expected_impl = quote! {
        unsafe impl ::ocaml_interop::ToOCaml<MySimpleEnum> for MySimpleEnum {
            fn to_ocaml<'ocaml_interop_gc>(
                &self,
                cr: &'ocaml_interop_gc mut ::ocaml_interop::OCamlRuntime
            ) -> ::ocaml_interop::OCaml<'ocaml_interop_gc, MySimpleEnum> {
                match self {
                    MySimpleEnum::A => {
                        unsafe { ::ocaml_interop::OCaml::new(cr, ::ocaml_interop::internal::make_ocaml_int(0isize)) }
                    }
                    MySimpleEnum::B(ref field0) => { #b_body }
                    MySimpleEnum::C { val: ref field0 } => { #c_body }
                    MySimpleEnum::D => {
                        unsafe { ::ocaml_interop::OCaml::new(cr, ::ocaml_interop::internal::make_ocaml_int(1isize)) }
                    }
                }
            }
        }
    };

    let actual_impl_result = expand_to_ocaml(input_enum);
    assert!(
        actual_impl_result.is_ok(),
        "expand_to_ocaml failed for simple enum: {:?}",
        actual_impl_result.as_ref().err().map(|e| e.to_string())
    );
    let actual_impl = actual_impl_result.unwrap();

    assert_eq!(actual_impl.to_string(), expected_impl.to_string());
}

#[test]
fn test_to_ocaml_polymorphic_enum_unit_variants() {
    let input_enum = quote! {
        #[ocaml(polymorphic_variant)]
        enum MyPolyEnum {
            Answer,
            Question,
        }
    };
    let answer_hash = expected_tag_hash("Answer");
    let question_hash = expected_tag_hash("Question");
    let expected_impl = quote! {
        unsafe impl ::ocaml_interop::ToOCaml<MyPolyEnum> for MyPolyEnum {
            fn to_ocaml<'ocaml_interop_gc>(
                &self,
                cr: &'ocaml_interop_gc mut ::ocaml_interop::OCamlRuntime
            ) -> ::ocaml_interop::OCaml<'ocaml_interop_gc, MyPolyEnum> {
                match self {
                    MyPolyEnum::Answer => {
                        let polytag = #answer_hash;
                        unsafe { ::ocaml_interop::OCaml::new(cr, polytag) }
                    }
                    MyPolyEnum::Question => {
                        let polytag = #question_hash;
                        unsafe { ::ocaml_interop::OCaml::new(cr, polytag) }
                    }
                }
            }
        }
    };

    let actual_impl_result = expand_to_ocaml(input_enum);
    assert!(
        actual_impl_result.is_ok(),
        "expand_to_ocaml failed for polymorphic enum: {:?}",
        actual_impl_result.as_ref().err().map(|e| e.to_string())
    );
    let actual_impl = actual_impl_result.unwrap();
    assert_eq!(actual_impl.to_string(), expected_impl.to_string());
}

#[test]
fn test_to_ocaml_generic_struct_placeholder() {
    let input_struct = quote! {
        struct MyGenericStruct<T, U: Clone> where U: std::fmt::Debug {
            data: T, // Will use DefaultOCamlMapping (if T implements it, otherwise compile error)
            info: U, // Will use DefaultOCamlMapping (if U implements it, otherwise compile error)
        }
    };
    let types = [
        quote! { <T as ::ocaml_interop::DefaultOCamlMapping>::OCamlType },
        quote! { <U as ::ocaml_interop::DefaultOCamlMapping>::OCamlType },
    ];
    let are_floats = are_floats(&types);
    let body = record_body(&["data", "info"], &types);
    let expected_impl = quote! {
        unsafe impl<T, U: Clone> ::ocaml_interop::ToOCaml<MyGenericStruct<T, U> > for MyGenericStruct<T, U>
        where
            U: std::fmt::Debug
        {
            fn to_ocaml<'ocaml_interop_gc>(
                &self,
                cr: &'ocaml_interop_gc mut ::ocaml_interop::OCamlRuntime
            ) -> ::ocaml_interop::OCaml<'ocaml_interop_gc, MyGenericStruct<T, U> > {
                #body
            }
        }

        impl<T, U: Clone> ::ocaml_interop::internal::KnownRecord<::ocaml_interop::internal::direction::ToOCaml> for MyGenericStruct<T, U> where U: std::fmt::Debug {
            const IS_FLOAT_RECORD: bool = #are_floats;
        }
    };

    let actual_impl_result = expand_to_ocaml(input_struct);
    assert!(
        actual_impl_result.is_ok(),
        "expand_to_ocaml failed for generic struct: {:?}",
        actual_impl_result.err().map(|e| e.to_string())
    );
    let actual_impl = actual_impl_result.unwrap();
    assert_eq!(actual_impl.to_string(), expected_impl.to_string());
}

#[test]
fn test_to_ocaml_unit_struct() {
    let input_struct = quote! {
        struct MyUnitStruct;
    };
    let expected_impl = quote! {
        unsafe impl ::ocaml_interop::ToOCaml<MyUnitStruct> for MyUnitStruct {
            fn to_ocaml<'ocaml_interop_gc>(
                &self,
                cr: &'ocaml_interop_gc mut ::ocaml_interop::OCamlRuntime
            ) -> ::ocaml_interop::OCaml<'ocaml_interop_gc, MyUnitStruct> {
                let record_root: ::ocaml_interop::BoxRoot<()> = ::ocaml_interop::BoxRoot::new(unsafe {
                    ::ocaml_interop::OCaml::new(cr, ::ocaml_interop::internal::caml_alloc(0usize, 0))
                });
                unsafe { ::ocaml_interop::OCaml::new(cr, record_root.get_raw()) }
            }
        }
    };

    let actual_impl_result = expand_to_ocaml(input_struct);
    assert!(
        actual_impl_result.is_ok(),
        "expand_to_ocaml failed for unit struct: {:?}",
        actual_impl_result.err().map(|e| e.to_string())
    );
    let actual_impl = actual_impl_result.unwrap();
    assert_eq!(actual_impl.to_string(), expected_impl.to_string());
}

#[test]
fn test_to_ocaml_tuple_struct() {
    let input_struct = quote! {
        struct MyTupleStruct(bool, Vec<String>);
    };
    let expected_impl = quote! {
        unsafe impl ::ocaml_interop::ToOCaml<MyTupleStruct> for MyTupleStruct {
            fn to_ocaml<'ocaml_interop_gc>(
                &self,
                cr: &'ocaml_interop_gc mut ::ocaml_interop::OCamlRuntime
            ) -> ::ocaml_interop::OCaml<'ocaml_interop_gc, MyTupleStruct> {
                let record_root: ::ocaml_interop::BoxRoot<()> = ::ocaml_interop::BoxRoot::new(unsafe {
                    ::ocaml_interop::OCaml::new(cr, ::ocaml_interop::internal::caml_alloc(2usize, 0))
                });

                let field_0_ocaml: ::ocaml_interop::OCaml< <bool as ::ocaml_interop::DefaultOCamlMapping>::OCamlType> = self.0.to_ocaml(cr);
                unsafe {
                    ::ocaml_interop::internal::store_field(record_root.get_raw(), 0usize, field_0_ocaml.raw());
                }

                let field_1_ocaml: ::ocaml_interop::OCaml< <Vec<String> as ::ocaml_interop::DefaultOCamlMapping>::OCamlType> = self.1.to_ocaml(cr);
                unsafe {
                    ::ocaml_interop::internal::store_field(record_root.get_raw(), 1usize, field_1_ocaml.raw());
                }

                unsafe { ::ocaml_interop::OCaml::new(cr, record_root.get_raw()) }
            }
        }

        impl ::ocaml_interop::internal::KnownRecord<::ocaml_interop::internal::direction::ToOCaml> for MyTupleStruct {
            const IS_FLOAT_RECORD: bool = false;
        }
    };

    let actual_impl_result = expand_to_ocaml(input_struct);
    assert!(
        actual_impl_result.is_ok(),
        "expand_to_ocaml failed for tuple struct: {:?}",
        actual_impl_result.err().map(|e| e.to_string())
    );
    let actual_impl = actual_impl_result.unwrap();
    assert_eq!(actual_impl.to_string(), expected_impl.to_string());
}

#[test]
fn test_to_ocaml_transparent_tuple_struct() {
    let expected_impl = quote! {
        unsafe impl ::ocaml_interop::ToOCaml<UserId> for UserId {
            fn to_ocaml<'ocaml_interop_gc>(
                &self,
                cr: &'ocaml_interop_gc mut ::ocaml_interop::OCamlRuntime
            ) -> ::ocaml_interop::OCaml<'ocaml_interop_gc, UserId> {
                ::ocaml_interop::internal::check_alias::<Self>();
                let field: ::ocaml_interop::OCaml<OCamlInt> = self.0.to_ocaml(cr);
                unsafe { field.cast() }
            }
        }
    };

    let actual_impl =
        expand_to_ocaml(transparent_user_id()).expect("expand the transparent UserId wrapper");
    assert_eq!(actual_impl.to_string(), expected_impl.to_string());
}

#[test]
fn test_layout_checks_are_constants() {
    let expand = |input| expand_to_ocaml(input).unwrap().to_string();

    // A concrete layout can be checked by `cargo check`.
    let code = expand(quote! {
        #[ocaml(as_ = "Point")]
        struct PointRef<'a> {
            x: &'a f64,
        }
    });
    let check = quote! { <PointRef<'static> as __OCamlInteropCheck>::CHECK }.to_string();
    assert!(code.contains(&check), "{code}");

    // A generic layout needs an inline constant for each concrete type.
    let code = expand(quote! {
        #[ocaml(as_ = "Pair")]
        struct PairRef<'a, T> {
            #[ocaml(as_ = "T")]
            first: &'a T,
        }
    });
    assert!(!code.contains("__OCamlInteropCheck"), "{code}");
    let check = quote! { ::ocaml_interop::internal::check_struct }.to_string();
    assert!(code.contains(&format!("const {{ {check}")), "{code}");
}

#[test]
fn test_to_ocaml_enum_with_field_as_attribute() {
    let input_enum = quote! {
        #[ocaml(as_ = "OCamlMovement")]
        pub enum Movement {
            Step(#[ocaml(as_ = "OCamlInt")] i64), // block, OCaml tag 0
            RotateLeft, // unit, OCaml int 0 (raw 1)
            RotateRight, // unit, OCaml int 1 (raw 3)
        }
    };
    let step_body = single_block_variant(0, quote! { OCamlInt });
    let expected_impl = quote! {
        unsafe impl ::ocaml_interop::ToOCaml<OCamlMovement> for Movement {
            fn to_ocaml<'ocaml_interop_gc>(
                &self,
                cr: &'ocaml_interop_gc mut ::ocaml_interop::OCamlRuntime
            ) -> ::ocaml_interop::OCaml<'ocaml_interop_gc, OCamlMovement> {
                match self {
                    Movement::Step(ref field0) => { #step_body }
                    Movement::RotateLeft => {
                        unsafe { ::ocaml_interop::OCaml::new(cr, ::ocaml_interop::internal::make_ocaml_int(0isize)) }
                    }
                    Movement::RotateRight => {
                        unsafe { ::ocaml_interop::OCaml::new(cr, ::ocaml_interop::internal::make_ocaml_int(1isize)) }
                    }
                }
            }
        }
    };

    let actual_impl_result = expand_to_ocaml(input_enum);
    assert!(
        actual_impl_result.is_ok(),
        "expand_to_ocaml failed for enum with field attribute: {:?}",
        actual_impl_result.as_ref().err().map(|e| e.to_string())
    );
    let actual_impl = actual_impl_result.unwrap();

    assert_eq!(actual_impl.to_string(), expected_impl.to_string());
}

#[test]
fn test_to_ocaml_polymorphic_enum_with_payloads() {
    let input_enum = quote! {
        #[ocaml(polymorphic_variant)]
        pub enum PolymorphicEnum {
            Unit,
            Single(f64),
            Multiple(i64, String),
        }
    };

    let unit_hash = expected_tag_hash("Unit");
    let single_hash = expected_tag_hash("Single");
    let multiple_hash = expected_tag_hash("Multiple");
    let expected_impl = quote! {
        unsafe impl ::ocaml_interop::ToOCaml<PolymorphicEnum> for PolymorphicEnum {
            fn to_ocaml<'ocaml_interop_gc>(
                &self,
                cr: &'ocaml_interop_gc mut ::ocaml_interop::OCamlRuntime
            ) -> ::ocaml_interop::OCaml<'ocaml_interop_gc, PolymorphicEnum> {
                match self {
                    PolymorphicEnum::Unit => {
                        let polytag = #unit_hash;
                        unsafe { ::ocaml_interop::OCaml::new(cr, polytag) }
                    }
                    PolymorphicEnum::Single(ref field0) => {
                        let polytag = #single_hash;
                        let block_root: ::ocaml_interop::BoxRoot<()> = ::ocaml_interop::BoxRoot::new(unsafe {
                            ::ocaml_interop::OCaml::new(cr, ::ocaml_interop::internal::caml_alloc(2usize, 0))
                        });
                        unsafe {
                            ::ocaml_interop::internal::store_field(block_root.get_raw(), 0usize, polytag);
                        }
                        let ocaml_payload_field0: ::ocaml_interop::OCaml< <f64 as ::ocaml_interop::DefaultOCamlMapping>::OCamlType> = field0.to_ocaml(cr);
                        unsafe {
                            ::ocaml_interop::internal::store_field(block_root.get_raw(), 1usize, ocaml_payload_field0.raw());
                        }
                        unsafe { ::ocaml_interop::OCaml::new(cr, block_root.get_raw()) }
                    }
                    PolymorphicEnum::Multiple(ref field0, ref field1) => {
                        let polytag = #multiple_hash;

                        let block_root: ::ocaml_interop::BoxRoot<()> = ::ocaml_interop::BoxRoot::new(unsafe {
                            ::ocaml_interop::OCaml::new(cr, ::ocaml_interop::internal::caml_alloc(2usize, 0))
                        });
                        unsafe {
                            ::ocaml_interop::internal::store_field(block_root.get_raw(), 0usize, polytag);
                        }

                        // Create a tuple for the multiple payloads
                        let tuple_root: ::ocaml_interop::BoxRoot<()> = ::ocaml_interop::BoxRoot::new(unsafe {
                            ::ocaml_interop::internal::alloc_tuple(cr, 2usize)
                        });

                        let ocaml_field0_for_tuple: ::ocaml_interop::OCaml< <i64 as ::ocaml_interop::DefaultOCamlMapping>::OCamlType> = field0.to_ocaml(cr);
                        unsafe { ::ocaml_interop::internal::store_field(tuple_root.get_raw(), 0usize, ocaml_field0_for_tuple.raw()); }

                        let ocaml_field1_for_tuple: ::ocaml_interop::OCaml< <String as ::ocaml_interop::DefaultOCamlMapping>::OCamlType> = field1.to_ocaml(cr);
                        unsafe { ::ocaml_interop::internal::store_field(tuple_root.get_raw(), 1usize, ocaml_field1_for_tuple.raw()); }

                        unsafe {
                            ::ocaml_interop::internal::store_field(block_root.get_raw(), 1usize, tuple_root.get_raw());
                        }
                        unsafe { ::ocaml_interop::OCaml::new(cr, block_root.get_raw()) }
                    }
                }
            }
        }
    };

    let actual_impl_result = expand_to_ocaml(input_enum);
    assert!(
        actual_impl_result.is_ok(),
        "expand_to_ocaml failed for polymorphic enum with payloads: {:?}",
        actual_impl_result.as_ref().err().map(|e| e.to_string())
    );
    let actual_impl = actual_impl_result.unwrap();

    assert_eq!(actual_impl.to_string(), expected_impl.to_string());
}
