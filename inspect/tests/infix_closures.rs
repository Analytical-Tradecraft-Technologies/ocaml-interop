//! Inspection of infix closures, the values OCaml uses for the second and
//! later functions of a `let rec f .. and g ..` definition.

mod common;

use common::{header, FakeHeap};
use ocaml_interop_inspect::{inspect_raw_value, ValueRepr};
use ocaml_sys::{Value as RawOCaml, CLOSURE, INFIX};

/// OCaml 5's `Make_closinfo(arity, startenv)`: the arity in the top byte and
/// the word offset of the environment, as an OCaml integer, in the rest.
fn closinfo(arity: usize, startenv: usize) -> RawOCaml {
    let info = (arity << 56) | (startenv << 1) | 1;
    RawOCaml::try_from(info).expect("closinfo fits in an OCaml value")
}

/// An infix pointer refers to the middle of its enclosing closure block, and
/// the words after it are code pointers and closure info rather than OCaml
/// values. The inspector must report it as a closure without following them.
///
/// The code pointers here refer to a fake block so that following one is
/// observable as a nested field instead of a read of arbitrary machine code.
#[test]
fn infix_closure_is_reported_without_reading_its_fields() {
    let code = FakeHeap::block(0, &[ocaml_sys::TRUE, ocaml_sys::TRUE]);
    let code_pointer = code.block_value();

    // Layout of `let rec f x = .. and g x = ..` with no free variables: f's
    // code and closinfo, then an infix header for g whose word size is g's
    // offset from the start of the closure, then g's code and closinfo.
    let closure = FakeHeap::new(vec![
        header(5, CLOSURE),
        code_pointer,
        closinfo(1, 5),
        header(3, INFIX),
        code_pointer,
        closinfo(1, 2),
    ]);
    let g = closure.value_at(4);

    let inspection = unsafe { inspect_raw_value(g) };

    match inspection.repr() {
        ValueRepr::Custom {
            tag, description, ..
        } => {
            assert_eq!(*tag, INFIX);
            assert!(
                description.contains("closure"),
                "unexpected description: {description}"
            );
        }
        other => panic!("expected the infix closure to be opaque, got {other}"),
    }
}
