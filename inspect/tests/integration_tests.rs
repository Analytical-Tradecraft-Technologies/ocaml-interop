// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

mod common;

use common::FakeHeap;
use ocaml_interop_inspect::{inspect_raw_value, ValueRepr};

#[test]
fn test_immediate_values() {
    // Test various immediate values

    // Integer values
    let int_zero = unsafe { inspect_raw_value(1) };
    match int_zero.repr() {
        ValueRepr::Immediate {
            value,
            interpretation,
        } => {
            assert_eq!(*value, 1); // OCaml encoding: (0 << 1) | 1 = 1
            assert!(interpretation.contains("integer 0"));
        }
        _ => panic!("Expected immediate value for zero"),
    }

    let int_positive = unsafe { inspect_raw_value((42_isize << 1) | 1) };
    match int_positive.repr() {
        ValueRepr::Immediate {
            value,
            interpretation,
        } => {
            assert_eq!(*value, 85); // OCaml encoding: (42 << 1) | 1 = 85
            assert!(interpretation.contains("integer 42"));
        }
        _ => panic!("Expected immediate value for 42"),
    }

    let int_negative = unsafe { inspect_raw_value((-10_isize << 1) | 1) };
    match int_negative.repr() {
        ValueRepr::Immediate {
            value,
            interpretation,
        } => {
            assert_eq!(*value, -19); // OCaml encoding: (-10 << 1) | 1 = -19
            assert!(interpretation.contains("integer -10"));
        }
        _ => panic!("Expected immediate value for -10"),
    }
}

#[test]
fn test_special_values() {
    // Test special OCaml values

    let unit_val = unsafe { inspect_raw_value(ocaml_sys::UNIT) };
    match unit_val.repr() {
        ValueRepr::Immediate { interpretation, .. } => {
            assert!(interpretation.contains("unit"));
        }
        _ => panic!("Expected immediate value for unit"),
    }

    let true_val = unsafe { inspect_raw_value(ocaml_sys::TRUE) };
    match true_val.repr() {
        ValueRepr::Immediate { interpretation, .. } => {
            assert!(interpretation.contains("true"));
        }
        _ => panic!("Expected immediate value for true"),
    }

    let false_val = unsafe { inspect_raw_value(ocaml_sys::FALSE) };
    match false_val.repr() {
        ValueRepr::Immediate { interpretation, .. } => {
            assert!(interpretation.contains("false"));
        }
        _ => panic!("Expected immediate value for false"),
    }

    let empty_list = unsafe { inspect_raw_value(ocaml_sys::EMPTY_LIST) };
    match empty_list.repr() {
        ValueRepr::Immediate { interpretation, .. } => {
            assert!(interpretation.contains("empty list"));
        }
        _ => panic!("Expected immediate value for empty list"),
    }

    let none_val = unsafe { inspect_raw_value(ocaml_sys::NONE) };
    match none_val.repr() {
        ValueRepr::Immediate { interpretation, .. } => {
            assert!(interpretation.contains("None"));
        }
        _ => panic!("Expected immediate value for None"),
    }
}

#[test]
fn test_value_type_checks() {
    let int_val = unsafe { inspect_raw_value((123_isize << 1) | 1) };
    assert!(int_val.repr().is_immediate());
    assert!(!int_val.repr().is_block());
    assert!(!int_val.repr().is_string());
    assert!(!int_val.repr().is_custom());
    assert!(!int_val.repr().is_error());
    assert_eq!(int_val.repr().type_name(), "immediate");
}

#[test]
fn test_compact_representation() {
    let int_val = unsafe { inspect_raw_value((999_isize << 1) | 1) };
    let compact = int_val.compact();

    // Compact representation should be concise and contain the essential info
    assert!(compact.contains("999"));
    assert!(!compact.contains('\n')); // Should be single line

    // Test that compact is shorter than full representation
    let full = format!("{}", int_val);
    assert!(compact.len() <= full.len());
}

#[test]
fn test_display_and_debug() {
    let int_val = unsafe { inspect_raw_value((456_isize << 1) | 1) };

    // Test Display trait
    let display_str = format!("{}", int_val);
    assert!(display_str.contains("456"));

    // Test Debug trait
    let debug_str = format!("{:?}", int_val);
    assert!(debug_str.contains("ValueInspector"));
}

#[test]
fn test_value_repr_display() {
    let int_val = unsafe { inspect_raw_value((789_isize << 1) | 1) };
    let display_str = format!("{}", int_val.repr());
    assert!(display_str.contains("Immediate"));
    assert!(display_str.contains("789"));
}

#[test]
fn test_large_integers() {
    // Test edge cases for OCaml integer representation

    // Maximum positive value that fits in OCaml int (platform dependent, but test a reasonably large one)
    let large_positive = unsafe { inspect_raw_value((1000000_isize << 1) | 1) };
    match large_positive.repr() {
        ValueRepr::Immediate { interpretation, .. } => {
            assert!(interpretation.contains("integer 1000000"));
        }
        _ => panic!("Expected immediate value for large positive"),
    }

    // Large negative value
    let large_negative = unsafe { inspect_raw_value((-500000_isize << 1) | 1) };
    match large_negative.repr() {
        ValueRepr::Immediate { interpretation, .. } => {
            assert!(interpretation.contains("integer -500000"));
        }
        _ => panic!("Expected immediate value for large negative"),
    }
}

#[test]
fn test_error_representation() {
    // Test the error representation type
    let error_repr = ValueRepr::Error {
        message: "Test error message".to_string(),
    };

    assert!(error_repr.is_error());
    assert!(!error_repr.is_immediate());
    assert_eq!(error_repr.type_name(), "error");

    let display_str = format!("{}", error_repr);
    assert!(display_str.contains("Error: Test error message"));
}

#[test]
fn test_inspector_clone() {
    let int_val = unsafe { inspect_raw_value((42_isize << 1) | 1) };
    let cloned = int_val.clone();

    // Ensure the clone has the same representation
    match (int_val.repr(), cloned.repr()) {
        (
            ValueRepr::Immediate {
                value: v1,
                interpretation: i1,
            },
            ValueRepr::Immediate {
                value: v2,
                interpretation: i2,
            },
        ) => {
            assert_eq!(v1, v2);
            assert_eq!(i1, i2);
        }
        _ => panic!("Expected both to be immediate values"),
    }
}

#[test]
fn test_multiple_inspections() {
    // Test that multiple inspections of the same value produce consistent results
    let raw_val = (100_isize << 1) | 1;

    let inspect1 = unsafe { inspect_raw_value(raw_val) };
    let inspect2 = unsafe { inspect_raw_value(raw_val) };

    assert_eq!(format!("{}", inspect1), format!("{}", inspect2));
    assert_eq!(inspect1.compact(), inspect2.compact());
}

/// Long string content is shortened to at most 50 bytes for display. The cut
/// must fall on a character boundary: here byte 50 is inside the two-byte 'é'
/// that follows 49 ASCII bytes, so the shown prefix stops before it.
#[test]
fn test_string_display_truncates_on_char_boundary() {
    let content = format!("{}é and some more text", "a".repeat(49));
    let repr = ValueRepr::String {
        byte_length: content.len(),
        content,
    };

    let display_str = format!("{}", repr);

    assert!(display_str.contains(&format!("\"{}...\"", "a".repeat(49))));
}

fn float_block(tag: u8, values: &[f64]) -> FakeHeap {
    let bytes: Vec<_> = values.iter().flat_map(|f| f.to_ne_bytes()).collect();
    let words: Vec<_> = bytes
        .chunks_exact(size_of::<ocaml_sys::Value>())
        .map(|word| ocaml_sys::Value::from_ne_bytes(word.try_into().expect("chunk is one word")))
        .collect();
    FakeHeap::block(tag, &words)
}

#[test]
fn boxed_float_reports_its_value() {
    let block = float_block(ocaml_sys::DOUBLE, &[1.5]);
    let inspection = unsafe { inspect_raw_value(block.block_value()) };
    assert_eq!(inspection.repr(), &ValueRepr::Float { value: 1.5 });
    assert!(inspection.repr().is_float());
    assert_eq!(inspection.repr().type_name(), "float");
    assert_eq!(inspection.to_string(), "Float(1.5)");
    assert_eq!(inspection.compact(), "1.5");
}

#[test]
fn boxed_float_with_the_wrong_size_stays_opaque() {
    let block = float_block(ocaml_sys::DOUBLE, &[1.5, -2.0]);
    let inspection = unsafe { inspect_raw_value(block.block_value()) };
    assert!(inspection.repr().is_custom());
}

#[test]
fn float_arrays_show_values_up_to_the_field_limit() {
    let mut values = [0.0; 12];
    values[..2].copy_from_slice(&[1.5, -2.0]);
    let array = float_block(ocaml_sys::DOUBLE_ARRAY, &values);
    let inspection = unsafe { inspect_raw_value(array.block_value()) };
    let ValueRepr::Block { size, fields, .. } = inspection.repr() else {
        panic!("expected a float array, got {inspection}");
    };
    assert_eq!(*size, values.len());
    assert_eq!(fields.len(), 11);
    for (field, &value) in fields[..10].iter().zip(&values) {
        assert_eq!(field, &ValueRepr::Float { value });
    }
    assert!(inspection.compact().contains("[1.5, -2.0, 0.0, ...]"));
    assert_eq!(fields[10].to_string(), "Error: ... and 2 more fields");
}

#[test]
fn tag_zero_descriptions_include_options_and_lists() {
    let some = FakeHeap::block(ocaml_sys::TAG_SOME, &[ocaml_sys::UNIT]);
    let cons = FakeHeap::block(
        ocaml_sys::TAG_CONS,
        &[ocaml_sys::UNIT, ocaml_sys::EMPTY_LIST],
    );
    for (block, expected) in [(some, "option Some"), (cons, "list cons cell")] {
        let inspection = unsafe { inspect_raw_value(block.block_value()) };
        match inspection.repr() {
            ValueRepr::Block { interpretation, .. } => assert!(interpretation.contains(expected)),
            other => panic!("expected a block, got {other}"),
        }
    }
}
