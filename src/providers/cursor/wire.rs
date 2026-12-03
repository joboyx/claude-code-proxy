//! Protobuf wire walker for the fields the typed `proto` structs do not model.
//!
//! prost drops unknown fields on decode. The bridge still needs some of them
//! raw: the conversation checkpoint goes back byte for byte, and an exec type
//! this build cannot name is logged by its field number.

/// One top-level field of a protobuf message.
#[derive(Debug, Clone, PartialEq)]
pub struct WireField<'a> {
    /// The field number.
    pub number: u64,
    /// The payload of a length-delimited field; `None` for the scalar wire
    /// types.
    pub bytes: Option<&'a [u8]>,
}

/// The top-level fields of `buf`, in wire order.
///
/// Returns `None` when `buf` is not a well-formed message.
pub fn top_level_fields(buf: &[u8]) -> Option<Vec<WireField<'_>>> {
    let mut pos = 0;
    let mut fields = Vec::new();
    while pos < buf.len() {
        let key = varint(buf, &mut pos)?;
        let bytes = match key & 7 {
            0 => {
                varint(buf, &mut pos)?;
                None
            }
            1 => {
                pos = pos.checked_add(8)?;
                None
            }
            2 => {
                let len = usize::try_from(varint(buf, &mut pos)?).ok()?;
                let end = pos.checked_add(len).filter(|end| *end <= buf.len())?;
                let bytes = &buf[pos..end];
                pos = end;
                Some(bytes)
            }
            5 => {
                pos = pos.checked_add(4)?;
                None
            }
            _ => return None,
        };
        fields.push(WireField {
            number: key >> 3,
            bytes,
        });
    }
    (pos == buf.len()).then_some(fields)
}

/// The raw bytes of the last top-level length-delimited field `number`.
pub fn length_delimited_field(buf: &[u8], number: u64) -> Option<&[u8]> {
    top_level_fields(buf)?
        .into_iter()
        .filter(|field| field.number == number)
        .filter_map(|field| field.bytes)
        .next_back()
}

fn varint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *buf.get(*pos)?;
        *pos += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_every_top_level_field_in_wire_order() {
        // id 1 = 3 (varint), field 28 len 3 "abc", exec_id 15 len 1 "e"
        let buf = [
            0x08, 0x03, 0xe2, 0x01, 0x03, b'a', b'b', b'c', 0x7a, 0x01, b'e',
        ];
        assert_eq!(
            top_level_fields(&buf),
            Some(vec![
                WireField {
                    number: 1,
                    bytes: None
                },
                WireField {
                    number: 28,
                    bytes: Some(b"abc")
                },
                WireField {
                    number: 15,
                    bytes: Some(b"e")
                },
            ])
        );
    }

    #[test]
    fn a_truncated_message_has_no_fields() {
        // field 2 claims 5 bytes, only 2 follow
        assert_eq!(top_level_fields(&[0x12, 0x05, b'a', b'b']), None);
    }
}
