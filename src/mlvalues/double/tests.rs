//! Checks the unboxed `float` accessors against blocks laid out as OCaml lays
//! them out on a 64-bit target: one `f64` per word, starting at the address
//! that the OCaml value points to. The blocks are Rust arrays, so these tests
//! need no OCaml runtime; the OCaml-caller tests cover the same paths on real
//! OCaml values.

use super::*;

/// Returns `fields` as an OCaml value would refer to it: the address of its
/// first word. The address is exposed so `ocaml_sys::field` may turn it back
/// into a pointer.
fn block_of(fields: &mut [f64]) -> RawOCaml {
    let address = fields.as_mut_ptr().expose_provenance();
    RawOCaml::try_from(address).expect("a Rust array's address fits in an isize")
}

/// The `f64` bit patterns OCaml must get back unchanged, including the ones
/// that compare unequal to themselves or equal to a different pattern.
fn awkward_values() -> [f64; 6] {
    [
        -0.0,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::MIN_POSITIVE / 2.0,
        f64::MAX,
    ]
}

#[test]
fn double_val_reads_the_first_word() {
    let mut boxed = [1.25];
    assert_eq!(unsafe { double_val(block_of(&mut boxed)) }, 1.25);
}

#[test]
fn double_flat_field_reads_each_field_in_order() {
    let mut fields = [0.5, 1.5, -2.25];
    let block = block_of(&mut fields);
    let read: Vec<f64> = (0..3)
        .map(|index| unsafe { double_flat_field(block, index) })
        .collect();
    assert_eq!(read, [0.5, 1.5, -2.25]);
}

#[test]
fn store_double_flat_field_writes_only_its_own_field() {
    let mut fields = [0.0; 3];
    let block = block_of(&mut fields);
    unsafe { store_double_flat_field(block, 1, 9.75) };
    assert_eq!(fields, [0.0, 9.75, 0.0]);
}

#[test]
fn stored_values_read_back_bit_for_bit() {
    let values = awkward_values();
    let mut fields = [0.0; 6];
    let block = block_of(&mut fields);
    for (index, value) in values.iter().enumerate() {
        unsafe { store_double_flat_field(block, index, *value) };
    }
    for (index, value) in values.iter().enumerate() {
        let read = unsafe { double_flat_field(block, index) };
        assert_eq!(read.to_bits(), value.to_bits(), "field {index}");
    }
}
