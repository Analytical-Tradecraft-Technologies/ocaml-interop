//! Inspection of OCaml string blocks, whose length is encoded in the padding
//! at the end of the block rather than stored as a field count.

mod common;

use common::{header, FakeHeap};
use ocaml_interop_inspect::{inspect_raw_value, ValueRepr};

/// Inspects an OCaml string holding `bytes` and returns the reported content
/// and byte length, failing the test if the value is not reported as a
/// string.
fn inspect_string(bytes: &[u8]) -> (String, usize) {
    let string = FakeHeap::string(bytes);
    let inspection = unsafe { inspect_raw_value(string.block_value()) };
    match inspection.repr() {
        ValueRepr::String {
            content,
            byte_length,
        } => (content.clone(), *byte_length),
        other => panic!("expected a string, got {other}"),
    }
}

/// The byte length is the OCaml string's length, not the size of its block,
/// including the edge cases where the string fills its last word exactly or
/// is empty and occupies one word of padding.
#[test]
fn string_reports_its_length_and_content() {
    assert_eq!(inspect_string(b""), (String::new(), 0));
    assert_eq!(inspect_string(b"abc"), ("abc".to_string(), 3));
    assert_eq!(inspect_string(b"abcdefg"), ("abcdefg".to_string(), 7));
    assert_eq!(inspect_string(b"abcdefgh"), ("abcdefgh".to_string(), 8));
}

/// OCaml strings are byte sequences. Bytes that are not UTF-8 are replaced
/// in the content, while the length stays that of the OCaml string.
#[test]
fn string_with_invalid_utf8_keeps_its_byte_length() {
    assert_eq!(inspect_string(b"a\xffb"), ("a\u{fffd}b".to_string(), 3));
}

/// Returns the compact, single-line view of an OCaml string holding `text`.
fn compact_string(text: &str) -> String {
    let string = FakeHeap::string(text.as_bytes());
    unsafe { inspect_raw_value(string.block_value()) }.compact()
}

/// The compact view shortens content longer than 20 bytes. Byte 20 here is
/// inside a two-byte 'é', so cutting there must back off to the character
/// boundary instead of panicking.
#[test]
fn compact_view_truncates_on_char_boundary() {
    let compact = compact_string(&format!("{}é and more", "a".repeat(19)));

    assert!(
        compact.starts_with(&format!("\"{}...\"", "a".repeat(19))),
        "unexpected compact view: {compact}"
    );
}

/// The compact view is one line of quoted text, so newlines, quotes and
/// backslashes in the content are escaped, whether or not it is truncated.
#[test]
fn compact_view_escapes_content() {
    assert_eq!(compact_string("a\nb\"c\\"), r#""a\nb\"c\\""#);
    assert_eq!(
        compact_string("line one\nline two\nline three"),
        r#""line one\nline two\nli..." (28 bytes)"#
    );
}

/// The final byte counts padding in the last word only. A whole word of
/// padding would still fit inside a two-word block, but cannot be valid.
#[test]
fn invalid_string_padding_is_reported() {
    const WORD_BYTES: usize = size_of::<ocaml_sys::Value>();
    let mut last_word = [0; WORD_BYTES];
    last_word[WORD_BYTES - 1] = u8::try_from(WORD_BYTES).expect("word size fits in a byte");
    let last_word = ocaml_sys::Value::from_ne_bytes(last_word);
    for block in [
        FakeHeap::new(vec![header(0, ocaml_sys::STRING), 0]),
        FakeHeap::block(ocaml_sys::STRING, &[last_word]),
        FakeHeap::block(ocaml_sys::STRING, &[0, last_word]),
    ] {
        let inspection = unsafe { inspect_raw_value(block.block_value()) };
        assert!(inspection.repr().is_error(), "{inspection}");
    }
}
