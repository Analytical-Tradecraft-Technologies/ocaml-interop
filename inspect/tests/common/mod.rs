//! Builders for OCaml-shaped memory owned by Rust.
//!
//! The inspector only reads headers and fields through raw pointers, so these
//! tests lay out blocks by hand instead of starting an OCaml runtime. Each
//! test crate uses a different subset of the helpers, hence the `dead_code`
//! allowance.
#![allow(dead_code)]

use ocaml_sys::Value as RawOCaml;
use std::cell::Cell;

/// A run of words laid out the way the OCaml heap lays out blocks: a header
/// word followed by that block's fields, possibly followed by further
/// headers and fields (as in a closure block with infix entries).
///
/// The words live in a heap allocation that never moves, so a value returned
/// by [`FakeHeap::value_at`] stays valid until the `FakeHeap` is dropped.
/// Words are `Cell`s so that a field can be pointed back at its own block
/// after the block's address is known, which is how cycles are built.
pub struct FakeHeap {
    words: Box<[Cell<RawOCaml>]>,
}

impl FakeHeap {
    /// Lays out `words` exactly as given; headers must be included by the
    /// caller (see [`header`]).
    pub fn new(words: Vec<RawOCaml>) -> Self {
        FakeHeap {
            words: words.into_iter().map(Cell::new).collect(),
        }
    }

    /// Lays out one block with the given tag whose fields are `fields`. The
    /// block's value is [`FakeHeap::block_value`].
    pub fn block(tag: u8, fields: &[RawOCaml]) -> Self {
        let mut words = Vec::with_capacity(fields.len() + 1);
        words.push(header(fields.len(), tag));
        words.extend_from_slice(fields);
        Self::new(words)
    }

    /// Lays out an OCaml string block holding `bytes`, padded the way the
    /// runtime pads strings: the last byte of the block holds the number of
    /// padding bytes before it, so that the length can be recovered from the
    /// word size, and there is always at least one padding byte.
    pub fn string(bytes: &[u8]) -> Self {
        let word_bytes = std::mem::size_of::<RawOCaml>();
        let wosize = bytes.len() / word_bytes + 1;
        let mut payload = vec![0u8; wosize * word_bytes];
        payload[..bytes.len()].copy_from_slice(bytes);
        let padding = payload.len() - 1 - bytes.len();
        payload[wosize * word_bytes - 1] = u8::try_from(padding).expect("padding fits in a byte");

        let mut words = Vec::with_capacity(wosize + 1);
        words.push(header(wosize, ocaml_sys::STRING));
        words.extend(
            payload
                .chunks_exact(word_bytes)
                .map(|chunk| RawOCaml::from_ne_bytes(chunk.try_into().expect("chunk is one word"))),
        );
        Self::new(words)
    }

    /// The OCaml value whose first field is word `index`, i.e. a pointer to
    /// the word just after a header at `index - 1`.
    pub fn value_at(&self, index: usize) -> RawOCaml {
        let address = self.words[index].as_ptr().expose_provenance();
        RawOCaml::try_from(address).expect("address fits in an OCaml value")
    }

    /// The value of a block built by [`FakeHeap::block`] or
    /// [`FakeHeap::string`], whose header is word 0.
    pub fn block_value(&self) -> RawOCaml {
        self.value_at(1)
    }

    /// Overwrites word `index`, for example to make a field refer to a block
    /// whose address was not known when the words were laid out.
    pub fn set(&self, index: usize, word: RawOCaml) {
        self.words[index].set(word);
    }
}

/// An OCaml block header with the given word size and tag, and colour bits
/// clear, which is what the inspector expects of a live block.
pub fn header(wosize: usize, tag: u8) -> RawOCaml {
    let header = (wosize << 10) | usize::from(tag);
    RawOCaml::try_from(header).expect("header fits in an OCaml value")
}
