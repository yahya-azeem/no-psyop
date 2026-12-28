//! Minimal protobuf wire-format encoder. This is only for building the
//! `proto.sdui.*Request` bodies observed in the capture; it is not a full
//! protobuf runtime.

/// Protobuf wire types used by this crate.
const WIRE_VARINT: u32 = 0;
const WIRE_FIXED64: u32 = 1;
const WIRE_LEN: u32 = 2;

/// Append a base-128 varint.
pub fn write_varint(mut value: u64, out: &mut Vec<u8>) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

/// A protobuf message under construction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message {
    bytes: Vec<u8>,
}

impl Message {
    pub fn new() -> Self {
        Self { bytes: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    pub fn raw(&mut self, bytes: &[u8]) -> &mut Self {
        self.bytes.extend_from_slice(bytes);
        self
    }

    fn tag(&mut self, field: u32, wire: u32) {
        debug_assert!(field > 0, "protobuf field numbers start at 1");
        write_varint(((field as u64) << 3) | wire as u64, &mut self.bytes);
    }

    /// Field with varint wire type. For negative `int64` values use
    /// [`Message::int64`].
    pub fn varint(&mut self, field: u32, value: u64) -> &mut Self {
        self.tag(field, WIRE_VARINT);
        write_varint(value, &mut self.bytes);
        self
    }

    /// `int64` field encoded as two's-complement varint (10 bytes for negative).
    pub fn int64(&mut self, field: u32, value: i64) -> &mut Self {
        self.varint(field, value as u64)
    }

    /// `double` field (fixed64, little-endian).
    pub fn double(&mut self, field: u32, value: f64) -> &mut Self {
        self.tag(field, WIRE_FIXED64);
        self.bytes.extend_from_slice(&value.to_le_bytes());
        self
    }

    /// Length-delimited field.
    pub fn bytes(&mut self, field: u32, value: &[u8]) -> &mut Self {
        self.tag(field, WIRE_LEN);
        write_varint(value.len() as u64, &mut self.bytes);
        self.bytes.extend_from_slice(value);
        self
    }

    /// UTF-8 string field.
    pub fn string(&mut self, field: u32, value: &str) -> &mut Self {
        self.bytes(field, value.as_bytes())
    }

    /// Embedded message field.
    pub fn message(&mut self, field: u32, value: &Message) -> &mut Self {
        self.bytes(field, &value.bytes)
    }
}

/// A decoded protobuf field, used by tests and offline inspection helpers.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldValue {
    Varint(u64),
    Fixed64([u8; 8]),
    Bytes(Vec<u8>),
    Fixed32([u8; 4]),
}

/// Decode one level of protobuf wire fields. This intentionally skips schema
/// interpretation; it is useful for checking request bodies offline.
pub fn decode_fields(mut input: &[u8]) -> Result<Vec<(u32, FieldValue)>, String> {
    let mut fields = Vec::new();
    while !input.is_empty() {
        let (tag, rest) = read_varint(input)?;
        input = rest;
        let field = (tag >> 3) as u32;
        let wire = (tag & 7) as u32;
        if field == 0 {
            return Err("field number 0".to_owned());
        }
        match wire {
            WIRE_VARINT => {
                let (value, rest) = read_varint(input)?;
                input = rest;
                fields.push((field, FieldValue::Varint(value)));
            }
            WIRE_FIXED64 => {
                if input.len() < 8 {
                    return Err("truncated fixed64".to_owned());
                }
                let mut value = [0u8; 8];
                value.copy_from_slice(&input[..8]);
                input = &input[8..];
                fields.push((field, FieldValue::Fixed64(value)));
            }
            WIRE_LEN => {
                let (len, rest) = read_varint(input)?;
                input = rest;
                let len = usize::try_from(len).map_err(|_| "length overflow".to_owned())?;
                if input.len() < len {
                    return Err("truncated length-delimited field".to_owned());
                }
                fields.push((field, FieldValue::Bytes(input[..len].to_vec())));
                input = &input[len..];
            }
            5 => {
                if input.len() < 4 {
                    return Err("truncated fixed32".to_owned());
                }
                let mut value = [0u8; 4];
                value.copy_from_slice(&input[..4]);
                input = &input[4..];
                fields.push((field, FieldValue::Fixed32(value)));
            }
            other => return Err(format!("unsupported wire type {other}")),
        }
    }
    Ok(fields)
}

fn read_varint(input: &[u8]) -> Result<(u64, &[u8]), String> {
    let mut value = 0u64;
    let mut shift = 0u32;
    for (i, &byte) in input.iter().enumerate() {
        if shift >= 64 {
            return Err("varint too long".to_owned());
        }
        value |= ((byte & 0x7f) as u64) << shift;
        if byte & 0x80 == 0 {
            return Ok((value, &input[i + 1..]));
        }
        shift += 7;
    }
    Err("truncated varint".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_expected_wire_types() {
        let mut m = Message::new();
        m.varint(1, 150)
            .string(2, "me")
            .double(3, 10.0)
            .bytes(4, &[])
            .int64(5, -21_600_000);
        let fields = decode_fields(m.as_bytes()).unwrap();
        assert_eq!(fields[0], (1, FieldValue::Varint(150)));
        assert_eq!(fields[1], (2, FieldValue::Bytes(b"me".to_vec())));
        assert_eq!(fields[2].0, 3);
        assert_eq!(fields[2].1, FieldValue::Fixed64(10.0f64.to_le_bytes()));
        assert_eq!(fields[3], (4, FieldValue::Bytes(Vec::new())));
        assert_eq!(fields[4], (5, FieldValue::Varint((-21_600_000i64) as u64)));
    }

    #[test]
    fn nested_message_round_trips() {
        let mut inner = Message::new();
        inner.string(1, "hello");
        let mut outer = Message::new();
        outer.message(6, &inner);
        let fields = decode_fields(outer.as_bytes()).unwrap();
        match &fields[0] {
            (6, FieldValue::Bytes(raw)) => {
                let nested = decode_fields(raw).unwrap();
                assert_eq!(nested[0], (1, FieldValue::Bytes(b"hello".to_vec())));
            }
            other => panic!("unexpected {other:?}"),
        }
    }
}
