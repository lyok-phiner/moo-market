use bytes::{Buf, BufMut, Bytes, BytesMut};

use crate::MooError;

pub const FRAME_HEADER_LEN: usize = 8;
pub const MAX_FRAME_BODY_LEN: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub proto_id: u32,
    pub serial_no: u32,
    pub body: Bytes,
}

impl Frame {
    pub fn new(proto_id: u32, serial_no: u32, body: impl Into<Bytes>) -> Self {
        Self {
            proto_id,
            serial_no,
            body: body.into(),
        }
    }
}

pub fn encode_frame(frame: &Frame) -> Result<BytesMut, MooError> {
    if frame.body.len() > MAX_FRAME_BODY_LEN {
        return Err(MooError::FrameEncode("body too large".into()));
    }
    let mut out = BytesMut::with_capacity(FRAME_HEADER_LEN + frame.body.len());
    out.put_u32_le(frame.proto_id);
    out.put_u32_le(frame.body.len() as u32);
    out.extend_from_slice(&frame.body);
    Ok(out)
}

pub fn decode_frame(src: &mut BytesMut) -> Result<Option<Frame>, MooError> {
    if src.len() < FRAME_HEADER_LEN {
        return Ok(None);
    }

    let mut header = &src[..FRAME_HEADER_LEN];
    let proto_id = header.get_u32_le();
    let body_len = header.get_u32_le() as usize;
    if body_len > MAX_FRAME_BODY_LEN {
        return Err(MooError::FrameDecode(format!("body too large: {body_len}")));
    }
    let needed = FRAME_HEADER_LEN + body_len;
    if src.len() < needed {
        return Ok(None);
    }

    src.advance(FRAME_HEADER_LEN);
    let body = src.split_to(body_len).freeze();
    Ok(Some(Frame::new(proto_id, 0, body)))
}
