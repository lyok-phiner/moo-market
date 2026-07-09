use bytes::{Buf, Bytes};

use crate::MooError;

/// Scan raw protobuf bytes and repair non-UTF-8 sequences in string-typed fields
/// of GroupData messages (field 1 = groupName) within a Response (field 4 = S2c).
///
/// This avoids the need for a full manual protobuf decoder while still tolerating
/// OpenD non-UTF-8 server data.
pub(super) fn fix_non_utf8_group_names(body: Bytes) -> Result<Bytes, MooError> {
    fn read_varint(buf: &mut Bytes) -> Result<u64, MooError> {
        let mut val: u64 = 0;
        let mut shift = 0;

        loop {
            if buf.is_empty() {
                return Err(MooError::ProtobufDecode("truncated varint".into()));
            }
            let byte = buf.get_u8();
            val |= ((byte & 0x7F) as u64) << shift;
            if byte & 0x80 == 0 {
                return Ok(val);
            }
            shift += 7;
            if shift >= 64 {
                return Err(MooError::ProtobufDecode("varint too long".into()));
            }
        }
    }

    fn read_tag(buf: &mut Bytes) -> Result<Option<(u32, u32)>, MooError> {
        if buf.is_empty() {
            return Ok(None);
        }
        let val = read_varint(buf)?;
        let tag = (val & 0x07) as u32;
        let field = (val >> 3) as u32;
        Ok(Some((field, tag)))
    }

    /// Repair non-UTF-8 sequences in a byte slice, replacing them with the
    /// replacement character (U+FFFD encoded as UTF-8: 0xEF 0xBF 0xBD).
    fn repair_utf8(data: &[u8]) -> Vec<u8> {
        let s = String::from_utf8_lossy(data);
        s.as_bytes().to_vec()
    }

    let mut out = Vec::new();
    let mut buf: Bytes = body;

    while let Some((field, wire_type)) = read_tag(&mut buf)? {
        match (field, wire_type) {
            (1, 0) => {
                // int32 retType: read varint and copy
                let val = read_varint(&mut buf)?;
                out.extend_from_slice(&encode_varint(val << 3)); // tag
                out.extend_from_slice(&encode_varint(val));
            }
            (2, 2) => {
                // string retMsg: read length and copy lossy if needed
                let len = read_varint(&mut buf)? as usize;
                if buf.len() < len {
                    return Err(MooError::ProtobufDecode("truncated retMsg".into()));
                }
                let raw = &buf[..len];
                // Tag + length
                let tag_bytes = encode_varint((2 << 3) | 2);
                let len_bytes = encode_varint(len as u64);
                out.extend_from_slice(&tag_bytes);
                out.extend_from_slice(&len_bytes);
                let repaired = repair_utf8(raw);
                out.extend_from_slice(&repaired);
                buf.advance(len);
            }
            (3, 0) => {
                // int32 errCode
                let val = read_varint(&mut buf)?;
                out.extend_from_slice(&encode_varint(3 << 3));
                out.extend_from_slice(&encode_varint(val));
            }
            (4, 2) => {
                // S2c message - must decode inner to fix groupName (field 1 of GroupData)
                let msg_len = read_varint(&mut buf)? as usize;
                if buf.len() < msg_len {
                    return Err(MooError::ProtobufDecode("truncated S2C".into()));
                }
                let inner = buf.split_to(msg_len);
                let repaired_s2c = repair_s2c(inner)?;
                out.extend_from_slice(&encode_varint((4 << 3) | 2));
                out.extend_from_slice(&encode_varint(repaired_s2c.len() as u64));
                out.extend_from_slice(&repaired_s2c);
            }
            _ => {
                // Skip unknown field
                let tag = wire_type;
                match tag {
                    0 => {
                        read_varint(&mut buf)?;
                    }
                    2 => {
                        let len = read_varint(&mut buf)? as usize;
                        if buf.len() < len {
                            return Err(MooError::ProtobufDecode("truncated unknown field".into()));
                        }
                        buf.advance(len);
                    }
                    5 => {
                        if buf.len() < 4 {
                            return Err(MooError::ProtobufDecode("truncated 32-bit field".into()));
                        }
                        buf.advance(4);
                    }
                    1 => {
                        if buf.len() < 8 {
                            return Err(MooError::ProtobufDecode("truncated 64-bit field".into()));
                        }
                        buf.advance(8);
                    }
                    _ => {
                        return Err(MooError::ProtobufDecode(format!(
                            "unsupported wire type {} in response",
                            tag
                        )));
                    }
                }
            }
        }
    }

    Ok(Bytes::from(out))
}

/// Repair non-UTF-8 groupName within S2c payload.
fn repair_s2c(mut inner: Bytes) -> Result<Vec<u8>, MooError> {
    fn read_varint(buf: &mut Bytes) -> Result<u64, MooError> {
        let mut val: u64 = 0;
        let mut shift = 0;
        loop {
            if buf.is_empty() {
                return Err(MooError::ProtobufDecode("truncated varint".into()));
            }
            let byte = buf.get_u8();
            val |= ((byte & 0x7F) as u64) << shift;
            if byte & 0x80 == 0 {
                return Ok(val);
            }
            shift += 7;
            if shift >= 64 {
                return Err(MooError::ProtobufDecode("varint too long".into()));
            }
        }
    }

    fn read_tag(buf: &mut Bytes) -> Result<Option<(u32, u32)>, MooError> {
        if buf.is_empty() {
            return Ok(None);
        }
        let val = read_varint(buf)?;
        Ok(Some(((val >> 3) as u32, (val & 0x07) as u32)))
    }

    let mut out = Vec::new();

    while let Some((field, wire_type)) = read_tag(&mut inner)? {
        match (field, wire_type) {
            (1, 2) => {
                // repeated GroupData
                let len = read_varint(&mut inner)? as usize;
                if inner.len() < len {
                    return Err(MooError::ProtobufDecode("truncated GroupData".into()));
                }
                let group_raw = inner.split_to(len);
                let repaired_group = repair_group_data(group_raw)?;
                out.extend_from_slice(&encode_varint((1 << 3) | 2));
                out.extend_from_slice(&encode_varint(repaired_group.len() as u64));
                out.extend_from_slice(&repaired_group);
            }
            _ => {
                let tag = wire_type;
                match tag {
                    0 => {
                        read_varint(&mut inner)?;
                    }
                    2 => {
                        let len = read_varint(&mut inner)? as usize;
                        if inner.len() < len {
                            return Err(MooError::ProtobufDecode("truncated s2c field".into()));
                        }
                        inner.advance(len);
                    }
                    _ => {
                        return Err(MooError::ProtobufDecode(format!(
                            "unsupported wire type {} in S2C",
                            tag
                        )));
                    }
                }
            }
        }
    }

    Ok(out)
}

/// Repair non-UTF-8 groupName within GroupData payload.
fn repair_group_data(mut data: Bytes) -> Result<Vec<u8>, MooError> {
    fn read_varint(buf: &mut Bytes) -> Result<u64, MooError> {
        let mut val: u64 = 0;
        let mut shift = 0;
        loop {
            if buf.is_empty() {
                return Err(MooError::ProtobufDecode("truncated varint".into()));
            }
            let byte = buf.get_u8();
            val |= ((byte & 0x7F) as u64) << shift;
            if byte & 0x80 == 0 {
                return Ok(val);
            }
            shift += 7;
            if shift >= 64 {
                return Err(MooError::ProtobufDecode("varint too long".into()));
            }
        }
    }

    fn read_tag(buf: &mut Bytes) -> Result<Option<(u32, u32)>, MooError> {
        if buf.is_empty() {
            return Ok(None);
        }
        let val = read_varint(buf)?;
        Ok(Some(((val >> 3) as u32, (val & 0x07) as u32)))
    }

    fn repair_utf8(data: &[u8]) -> Vec<u8> {
        let s = String::from_utf8_lossy(data);
        s.as_bytes().to_vec()
    }

    let mut out = Vec::new();

    while let Some((field, wire_type)) = read_tag(&mut data)? {
        match (field, wire_type) {
            (1, 2) => {
                // string groupName = need to repair UTF-8
                let len = read_varint(&mut data)? as usize;
                if data.len() < len {
                    return Err(MooError::ProtobufDecode("truncated groupName".into()));
                }
                let raw = &data[..len];
                let repaired = repair_utf8(raw);
                // Only rewrite if different (avoids unnecessary allocation)
                if repaired.len() != len || &repaired[..] != raw {
                    let tag_bytes = encode_varint((1 << 3) | 2);
                    let len_bytes = encode_varint(repaired.len() as u64);
                    out.extend_from_slice(&tag_bytes);
                    out.extend_from_slice(&len_bytes);
                    out.extend_from_slice(&repaired);
                } else {
                    out.extend_from_slice(&encode_varint((1 << 3) | 2));
                    out.extend_from_slice(&encode_varint(len as u64));
                    out.extend_from_slice(raw);
                }
                data.advance(len);
            }
            (2, 0) => {
                // int32 groupType
                let val = read_varint(&mut data)?;
                out.extend_from_slice(&encode_varint(2 << 3));
                out.extend_from_slice(&encode_varint(val));
            }
            _ => {
                let tag = wire_type;
                match tag {
                    0 => {
                        read_varint(&mut data)?;
                    }
                    2 => {
                        let len = read_varint(&mut data)? as usize;
                        if data.len() < len {
                            return Err(MooError::ProtobufDecode("truncated group field".into()));
                        }
                        data.advance(len);
                    }
                    _ => {
                        return Err(MooError::ProtobufDecode(format!(
                            "unsupported wire type {} in GroupData",
                            tag
                        )));
                    }
                }
            }
        }
    }

    Ok(out)
}

/// Encode a protobuf varint.
fn encode_varint(mut val: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    loop {
        if val < 0x80 {
            bytes.push(val as u8);
            return bytes;
        }
        bytes.push((val as u8 & 0x7F) | 0x80);
        val >>= 7;
    }
}
