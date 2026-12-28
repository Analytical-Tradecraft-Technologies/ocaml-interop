// Copyright (c) Viable Systems and TezEdge Contributors
// SPDX-License-Identifier: MIT

//! Core value inspection functionality.

use crate::value_repr::ValueRepr;
use ocaml_sys::{
    field as field_val, is_block, is_long, string_val, tag_val, wosize_val, Value as RawOCaml,
    CLOSURE, DOUBLE, DOUBLE_ARRAY, NO_SCAN, STRING,
};
use std::collections::HashMap;
use std::fmt;

/// Maximum depth for recursive inspection to avoid infinite loops
const MAX_DEPTH: usize = 8;

/// Maximum number of fields to display for blocks to keep output readable
const MAX_FIELDS_DISPLAY: usize = 10;

const WORDS_PER_FLOAT: usize = size_of::<f64>() / size_of::<RawOCaml>();

/// A value inspector that can analyze and display OCaml runtime values.
#[derive(Clone)]
pub struct ValueInspector {
    repr: ValueRepr,
}

impl ValueInspector {
    /// Inspect a raw OCaml value and create a new inspector.
    ///
    /// This function analyzes the given raw OCaml value and creates a
    /// representation that shows its internal structure.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the `RawOCaml` value is valid and points
    /// to a properly initialized OCaml value.
    pub unsafe fn inspect(raw: RawOCaml) -> Self {
        let repr = Self::inspect_value_recursive(raw, 0, &mut HashMap::new());
        ValueInspector { repr }
    }

    /// Get the value representation.
    pub fn repr(&self) -> &ValueRepr {
        &self.repr
    }

    /// Get a compact single-line representation of the value.
    pub fn compact(&self) -> String {
        Self::compact_repr(&self.repr, 0)
    }

    /// Recursively inspect an OCaml value with depth tracking.
    ///
    /// `expanded` maps each block whose fields this inspection has already
    /// expanded to the depth it was expanded at; see
    /// [`Self::inspect_regular_block`].
    unsafe fn inspect_value_recursive(
        raw: RawOCaml,
        depth: usize,
        expanded: &mut HashMap<RawOCaml, usize>,
    ) -> ValueRepr {
        if depth > MAX_DEPTH {
            return ValueRepr::Error {
                message: format!("Maximum inspection depth ({}) exceeded", MAX_DEPTH),
            };
        }

        if is_long(raw) {
            // Immediate value
            Self::inspect_immediate(raw)
        } else if is_block(raw) {
            // Block value
            Self::inspect_block(raw, depth, expanded)
        } else {
            ValueRepr::Error {
                message: "Invalid OCaml value: neither immediate nor block".to_string(),
            }
        }
    }

    /// Inspect an immediate (non-block) value.
    unsafe fn inspect_immediate(raw: RawOCaml) -> ValueRepr {
        let value: isize = raw;

        // OCaml integers are represented as (value << 1) | 1
        let interpretation = if value & 1 == 1 {
            // This is a tagged integer
            let int_val = value >> 1;

            // Special handling for known OCaml constants
            if raw == ocaml_sys::TRUE {
                format!("integer {} (likely boolean true)", int_val)
            } else if raw == 0x1 {
                // UNIT, FALSE, NONE, EMPTY_LIST all have value 0x1
                // These all decode to integer 0, so we list all possibilities
                "integer 0 (could be: unit, boolean false, empty list, None)".to_string()
            } else {
                format!("integer {}", int_val)
            }
        } else {
            // This should not happen for immediate values in practice
            format!("raw immediate value {:#x}", value)
        };

        ValueRepr::Immediate {
            value,
            interpretation,
        }
    }

    /// Inspect a block value.
    unsafe fn inspect_block(
        raw: RawOCaml,
        depth: usize,
        expanded: &mut HashMap<RawOCaml, usize>,
    ) -> ValueRepr {
        let tag = tag_val(raw);
        let size = wosize_val(raw);

        match tag {
            // String tag
            t if t == STRING => Self::inspect_string(raw),

            // Double array tag (float array)
            DOUBLE_ARRAY => Self::inspect_float_array(raw, size),

            // Closure tag
            t if t == CLOSURE => ValueRepr::Custom {
                tag,
                size,
                description: "function closure".to_string(),
            },

            // Infix closure: a later function of a `let rec .. and ..`,
            // pointing into the middle of the enclosing closure block. Its
            // header's word size is its offset into that block, and the
            // words after it are code pointers and closure info, so none of
            // them can be read as OCaml values.
            t if t == ocaml_sys::INFIX => ValueRepr::Custom {
                tag,
                size,
                description: format!(
                    "function closure (infix, {} words into its enclosing closure)",
                    size
                ),
            },

            // A boxed float holds one unboxed double. Check its size before
            // reading the payload, which can be word-aligned only.
            DOUBLE if size == WORDS_PER_FLOAT => Self::inspect_float(raw, 0),

            // Custom blocks (for custom C types, bigarrays, etc.)
            t if t >= NO_SCAN => ValueRepr::Custom {
                tag,
                size,
                description: Self::describe_custom_block(tag),
            },

            // Regular block (variant, tuple, record, etc.)
            _ => Self::inspect_regular_block(raw, tag, size, depth, expanded),
        }
    }

    /// Inspect a string value.
    ///
    /// The length is computed from the block itself, as `caml_string_length`
    /// does, so no OCaml runtime function is called: the last byte of the
    /// block holds the number of padding bytes that precede it, and the
    /// string is everything before the padding. Bytes that are not UTF-8 are
    /// replaced in the reported content.
    unsafe fn inspect_string(raw: RawOCaml) -> ValueRepr {
        let block_bytes = wosize_val(raw) * std::mem::size_of::<RawOCaml>();
        let Some(last) = block_bytes.checked_sub(1) else {
            return ValueRepr::Error {
                message: "Invalid OCaml string: block has no words".to_string(),
            };
        };
        // The caller guarantees `raw` is a valid block, so all of its words
        // are readable.
        let bytes = std::slice::from_raw_parts(string_val(raw), block_bytes);
        let padding = usize::from(bytes[last]);
        if padding >= size_of::<RawOCaml>() {
            return ValueRepr::Error {
                message: format!("Invalid OCaml string: {padding} padding bytes in the last word"),
            };
        }
        let byte_length = last - padding;

        ValueRepr::String {
            content: String::from_utf8_lossy(&bytes[..byte_length]).into_owned(),
            byte_length,
        }
    }

    /// Read a double from a boxed float or a flat block of doubles. The
    /// caller checks that the entire double fits in the block.
    unsafe fn inspect_float(raw: RawOCaml, index: usize) -> ValueRepr {
        ValueRepr::Float {
            value: field_val(raw, 0).cast::<f64>().add(index).read_unaligned(),
        }
    }

    /// Float arrays and records with only float fields share this layout.
    unsafe fn inspect_float_array(raw: RawOCaml, words: usize) -> ValueRepr {
        if !words.is_multiple_of(WORDS_PER_FLOAT) {
            return ValueRepr::Error {
                message: "Invalid float array: incomplete double".to_string(),
            };
        }
        let size = words / WORDS_PER_FLOAT;
        ValueRepr::Block {
            tag: DOUBLE_ARRAY,
            size,
            fields: Self::inspect_fields(size, |i| Self::inspect_float(raw, i)),
            interpretation: format!("float array or record of {size} floats"),
        }
    }

    /// Limit both ordinary fields and flat float fields to the display budget.
    fn inspect_fields(
        size: usize,
        inspect_field: impl FnMut(usize) -> ValueRepr,
    ) -> Vec<ValueRepr> {
        let mut fields: Vec<_> = (0..size.min(MAX_FIELDS_DISPLAY))
            .map(inspect_field)
            .collect();
        if size > MAX_FIELDS_DISPLAY {
            fields.push(ValueRepr::Error {
                message: format!("... and {} more fields", size - MAX_FIELDS_DISPLAY),
            });
        }
        fields
    }

    /// Inspect a regular block (variant, tuple, record, etc.).
    ///
    /// A block's fields are expanded the first time the block is reached.
    /// A later reference to it, whether from sharing or from a cycle, is
    /// reported as a back-reference, unless it is shallower than the earlier
    /// expansion: that one may have been cut off by the depth limit, so the
    /// block is expanded again to show what it can. Without this tracking, a
    /// block shared by every field of its parent is expanded once per path to
    /// it, which grows exponentially with nesting depth; with it, each block
    /// is expanded at most once per depth level.
    unsafe fn inspect_regular_block(
        raw: RawOCaml,
        tag: u8,
        size: usize,
        depth: usize,
        expanded: &mut HashMap<RawOCaml, usize>,
    ) -> ValueRepr {
        if expanded
            .get(&raw)
            .is_some_and(|&expanded_at| expanded_at <= depth)
        {
            return ValueRepr::Error {
                message: format!(
                    "Back-reference to block {:#x} (tag={}, size={}), already shown",
                    raw, tag, size
                ),
            };
        }
        expanded.insert(raw, depth);

        let interpretation = Self::interpret_block_type(tag, size);

        let fields = Self::inspect_fields(size, |i| {
            let field_raw = *field_val(raw, i);
            Self::inspect_value_recursive(field_raw, depth + 1, expanded)
        });

        ValueRepr::Block {
            tag,
            size,
            fields,
            interpretation,
        }
    }

    /// Interpret the type of a block based on its tag and size.
    fn interpret_block_type(tag: u8, size: usize) -> String {
        match tag {
            0 => match size {
                0 => "variant constructor or unit tuple".to_string(),
                1 => "option Some or single-field record".to_string(),
                2 => "list cons cell (::), pair tuple or record".to_string(),
                n => format!("tuple/record with {} fields", n),
            },
            1..=255 => format!("variant constructor with tag {}", tag),
        }
    }

    /// Describe a custom block based on its tag.
    fn describe_custom_block(tag: u8) -> String {
        match tag {
            t if t == NO_SCAN => "abstract/custom block".to_string(),
            255 => "bigarray or similar".to_string(),
            _ => format!("custom block (tag {})", tag),
        }
    }

    /// Create a compact representation that fits on one line.
    fn compact_repr(repr: &ValueRepr, depth: usize) -> String {
        const MAX_COMPACT_DEPTH: usize = 3;

        if depth > MAX_COMPACT_DEPTH {
            return "...".to_string();
        }

        match repr {
            ValueRepr::Immediate { interpretation, .. } => interpretation.clone(),
            ValueRepr::String {
                content,
                byte_length,
            } => {
                // Content is the string's real text, so the cut backs off to
                // a character boundary: splitting a multi-byte UTF-8
                // character would panic. The text is escaped so that a
                // newline cannot break the single line, and quotes or
                // backslashes cannot end the quoted text early.
                if content.len() > 20 {
                    let end = content.floor_char_boundary(20);
                    format!(
                        "\"{}...\" ({} bytes)",
                        content[..end].escape_debug(),
                        byte_length
                    )
                } else {
                    format!("\"{}\"", content.escape_debug())
                }
            }
            ValueRepr::Block {
                tag,
                size,
                fields,
                interpretation,
            } => {
                if fields.is_empty() {
                    format!("{} (tag={}, size={})", interpretation, tag, size)
                } else if fields.len() == 1 {
                    format!(
                        "{} [{}]",
                        interpretation,
                        Self::compact_repr(&fields[0], depth + 1)
                    )
                } else {
                    let field_reprs: Vec<String> = fields
                        .iter()
                        .take(3)
                        .map(|f| Self::compact_repr(f, depth + 1))
                        .collect();
                    let fields_str = if fields.len() > 3 {
                        format!("{}, ...", field_reprs.join(", "))
                    } else {
                        field_reprs.join(", ")
                    };
                    format!("{} [{}]", interpretation, fields_str)
                }
            }
            ValueRepr::Float { value } => format!("{value:?}"),
            ValueRepr::Custom {
                description,
                tag,
                size,
            } => {
                format!("{} (tag={}, size={})", description, tag, size)
            }
            ValueRepr::Error { message } => {
                format!("Error: {}", message)
            }
        }
    }
}

impl fmt::Display for ValueInspector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.repr)
    }
}

impl fmt::Debug for ValueInspector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ValueInspector")
            .field("repr", &self.repr)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_immediate_value_interpretation() {
        // Test OCaml integer encoding
        // OCaml integers are encoded as (value << 1) | 1
        let ocaml_int_5 = (5 << 1) | 1; // Should be 11 in binary

        unsafe {
            let inspector = ValueInspector::inspect(ocaml_int_5 as RawOCaml);
            match inspector.repr() {
                ValueRepr::Immediate {
                    value,
                    interpretation,
                } => {
                    assert_eq!(*value, ocaml_int_5 as isize);
                    assert!(interpretation.contains("integer 5"));
                }
                _ => panic!("Expected immediate value"),
            }
        }
    }

    #[test]
    fn test_unit_value() {
        unsafe {
            let inspector = ValueInspector::inspect(ocaml_sys::UNIT);
            match inspector.repr() {
                ValueRepr::Immediate { interpretation, .. } => {
                    // Unit is one of the possibilities for 0x1
                    assert!(interpretation.contains("unit"));
                }
                _ => panic!("Expected immediate value for unit"),
            }
        }
    }

    #[test]
    fn test_boolean_values() {
        unsafe {
            let true_inspector = ValueInspector::inspect(ocaml_sys::TRUE);
            match true_inspector.repr() {
                ValueRepr::Immediate { interpretation, .. } => {
                    assert!(interpretation.contains("true"));
                }
                _ => panic!("Expected immediate value for true"),
            }

            let false_inspector = ValueInspector::inspect(ocaml_sys::FALSE);
            match false_inspector.repr() {
                ValueRepr::Immediate { interpretation, .. } => {
                    // False is one of the possibilities for 0x1
                    assert!(interpretation.contains("false"));
                }
                _ => panic!("Expected immediate value for false"),
            }
        }
    }

    #[test]
    fn test_compact_representation() {
        unsafe {
            let inspector = ValueInspector::inspect((42 << 1) | 1);
            let compact = inspector.compact();
            assert!(compact.contains("42"));
            assert!(!compact.contains('\n')); // Should be single line
        }
    }
}
