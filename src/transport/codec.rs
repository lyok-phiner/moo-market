use bytes::{BufMut, Bytes, BytesMut};
use sha1::{Digest, Sha1};

use crate::MooError;

pub const OPEND_MAGIC: &[u8; 2] = b"FT";
pub const OPEND_HEADER_LEN: usize = 44;
pub const MAX_PACKET_BODY_LEN: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpendPacket {
    pub proto_id: u32,
    pub proto_fmt: u8,
    pub serial_no: u32,
    pub body: Bytes,
}

impl OpendPacket {
    pub fn protobuf(proto_id: u32, serial_no: u32, body: impl Into<Bytes>) -> Self {
        Self {
            proto_id,
            proto_fmt: 0,
            serial_no,
            body: body.into(),
        }
    }
}

pub fn encode_packet(packet: &OpendPacket) -> Result<BytesMut, MooError> {
    if packet.body.len() > MAX_PACKET_BODY_LEN {
        return Err(MooError::FrameEncode("packet body too large".into()));
    }

    let mut out = BytesMut::with_capacity(OPEND_HEADER_LEN + packet.body.len());
    out.extend_from_slice(OPEND_MAGIC);
    out.put_u32_le(packet.proto_id);
    out.put_u8(packet.proto_fmt);
    out.put_u8(0);
    out.put_u32_le(packet.serial_no);
    out.put_u32_le(packet.body.len() as u32);
    out.extend_from_slice(&body_sha1_prefix(&packet.body));
    out.extend_from_slice(&[0_u8; 8]);
    out.extend_from_slice(&packet.body);
    Ok(out)
}

pub fn decode_packet(src: &mut BytesMut) -> Result<Option<OpendPacket>, MooError> {
    if src.len() < OPEND_HEADER_LEN {
        return Ok(None);
    }
    if &src[0..2] != OPEND_MAGIC {
        return Err(MooError::FrameDecode("invalid OpenD packet magic".into()));
    }

    let proto_id = read_u32_le_at(src, 2);
    let proto_fmt = src[6];
    let serial_no = read_u32_le_at(src, 8);
    let body_len = read_u32_le_at(src, 12) as usize;
    if body_len > MAX_PACKET_BODY_LEN {
        return Err(MooError::FrameDecode(format!(
            "packet body too large: {body_len}"
        )));
    }
    let needed = OPEND_HEADER_LEN + body_len;
    if src.len() < needed {
        return Ok(None);
    }

    let expected_hash = &src[16..36];
    let actual_hash = body_sha1_prefix(&src[OPEND_HEADER_LEN..needed]);
    if expected_hash != actual_hash.as_slice() {
        return Err(MooError::FrameDecode(
            "OpenD packet body SHA1 mismatch".into(),
        ));
    }

    let _ = src.split_to(OPEND_HEADER_LEN);
    let body = src.split_to(body_len).freeze();
    Ok(Some(OpendPacket {
        proto_id,
        proto_fmt,
        serial_no,
        body,
    }))
}

fn read_u32_le_at(src: &BytesMut, offset: usize) -> u32 {
    let mut bytes = [0_u8; 4];
    bytes.copy_from_slice(&src[offset..offset + 4]);
    u32::from_le_bytes(bytes)
}

fn body_sha1_prefix(body: &[u8]) -> [u8; 20] {
    let digest = Sha1::digest(body);
    digest.into()
}
