use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::MooError;

pub const DEFAULT_MAX_FRAME_LEN: usize = 16 * 1024 * 1024;

pub async fn read_framed_message<R>(
    reader: &mut R,
    max_frame_len: usize,
) -> Result<Vec<u8>, MooError>
where
    R: AsyncRead + Unpin,
{
    let len = reader
        .read_u32()
        .await
        .map_err(|err| MooError::FrameDecode(err.to_string()))? as usize;
    if len > max_frame_len {
        return Err(MooError::FrameDecode(format!(
            "IPC frame length {len} exceeds max {max_frame_len}"
        )));
    }
    let mut body = vec![0_u8; len];
    reader
        .read_exact(&mut body)
        .await
        .map_err(|err| MooError::FrameDecode(err.to_string()))?;
    Ok(body)
}

pub async fn write_framed_message<W>(writer: &mut W, bytes: &[u8]) -> Result<(), MooError>
where
    W: AsyncWrite + Unpin,
{
    if bytes.len() > u32::MAX as usize {
        return Err(MooError::FrameEncode(format!(
            "IPC frame length {} exceeds u32::MAX",
            bytes.len()
        )));
    }
    writer
        .write_u32(bytes.len() as u32)
        .await
        .map_err(|err| MooError::FrameEncode(err.to_string()))?;
    writer
        .write_all(bytes)
        .await
        .map_err(|err| MooError::FrameEncode(err.to_string()))?;
    writer
        .flush()
        .await
        .map_err(|err| MooError::FrameEncode(err.to_string()))
}
