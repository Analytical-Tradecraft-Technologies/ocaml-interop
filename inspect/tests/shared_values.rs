//! Inspection of values that are reachable more than once, either because a
//! block is shared by several fields or because a block refers back to an
//! enclosing block.

mod common;

use common::FakeHeap;
use ocaml_interop_inspect::{inspect_raw_value, ValueRepr};

/// Number of fields of each block in the shared chain below. It matches the
/// inspector's per-block display limit so that every field is visited.
const FANOUT: usize = 10;

/// Counts every node of an inspection result, i.e. how much the inspector
/// expanded.
fn count_nodes(repr: &ValueRepr) -> usize {
    match repr {
        ValueRepr::Block { fields, .. } => 1 + fields.iter().map(count_nodes).sum::<usize>(),
        _ => 1,
    }
}

/// Builds `levels` blocks above a leaf pair, where each block's fields all
/// refer to the block below it, as `let a = [| x; x; .. |]` nesting does.
/// Returns every block, so that they stay alive, with the outermost last.
fn shared_chain(levels: usize) -> Vec<FakeHeap> {
    let mut blocks = vec![FakeHeap::block(0, &[ocaml_sys::TRUE, ocaml_sys::FALSE])];
    for _ in 0..levels {
        let below = blocks.last().expect("chain starts non-empty").block_value();
        blocks.push(FakeHeap::block(0, &[below; FANOUT]));
    }
    blocks
}

/// A block shared by every field of its parent is expanded once. Without
/// that, five levels of sharing expand to over 300,000 nodes, and the nine
/// levels the depth limit allows would expand to about 10^9.
#[test]
fn shared_block_is_expanded_once() {
    let levels = 5;
    let blocks = shared_chain(levels);
    let root = blocks.last().expect("chain is non-empty").block_value();

    let inspection = unsafe { inspect_raw_value(root) };

    // Each level is one block, its first field expanded, and nine
    // back-references; the leaf is one block with two immediates.
    let expected = levels * (1 + FANOUT - 1) + 3;
    assert_eq!(count_nodes(inspection.repr()), expected);
}

/// A block whose field refers to the block itself is reported with a
/// back-reference instead of being expanded until the depth limit.
#[test]
fn cyclic_block_is_reported_as_back_reference() {
    let block = FakeHeap::block(0, &[ocaml_sys::UNIT, ocaml_sys::TRUE]);
    // Word 0 is the header, so word 1 is field 0.
    block.set(1, block.block_value());

    let inspection = unsafe { inspect_raw_value(block.block_value()) };

    match inspection.repr() {
        ValueRepr::Block { fields, .. } => match &fields[0] {
            ValueRepr::Error { message } => assert!(
                message.contains("already shown"),
                "unexpected message: {message}"
            ),
            other => panic!("expected a back-reference, got {other}"),
        },
        other => panic!("expected a block, got {other}"),
    }
}

/// A shared block first reached deep enough that the depth limit cuts its
/// fields off is expanded again when a shorter path reaches it, so its
/// contents are still shown.
#[test]
fn shallower_path_expands_a_depth_truncated_block() {
    // `Some 42`, reached first through seven single-field wrappers, which
    // puts it at the depth limit, then directly from the root.
    let shared = FakeHeap::block(0, &[unsafe { ocaml_sys::val_int(42) }]);
    let mut wrappers = vec![FakeHeap::block(0, &[shared.block_value()])];
    for _ in 1..7 {
        let inner = wrappers.last().expect("starts non-empty").block_value();
        wrappers.push(FakeHeap::block(0, &[inner]));
    }
    let outermost = wrappers.last().expect("non-empty").block_value();
    let root = FakeHeap::block(0, &[outermost, shared.block_value()]);

    let inspection = unsafe { inspect_raw_value(root.block_value()) };

    let ValueRepr::Block { fields, .. } = inspection.repr() else {
        panic!("expected the root block, got {}", inspection.repr());
    };
    match &fields[1] {
        ValueRepr::Block { fields, .. } => assert!(
            matches!(&fields[0], ValueRepr::Immediate { interpretation, .. } if interpretation == "integer 42"),
            "expected the integer 42, got {}",
            fields[0]
        ),
        other => panic!("expected the shared block to be shown, got {other}"),
    }
}
