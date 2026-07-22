use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

#[derive(Debug)]
pub enum IpcError {
    FrameEncode(String),
    FrameDecode(String),
}
impl std::fmt::Display for IpcError { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { match self { Self::FrameEncode(v) => write!(f, "frame encode failed: {v}"), Self::FrameDecode(v) => write!(f, "frame decode failed: {v}") } } }
impl std::error::Error for IpcError {}

pub const DEFAULT_MAX_FRAME_LEN: usize = 16 * 1024 * 1024;

#[derive(Debug)]
pub enum IpcFrameReadError {
    Disconnected(String),
    Malformed(IpcError),
}

impl std::fmt::Display for IpcFrameReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Disconnected(message) => write!(f, "IPC disconnected: {message}"),
            Self::Malformed(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for IpcFrameReadError {}

impl From<IpcFrameReadError> for IpcError {
    fn from(value: IpcFrameReadError) -> Self {
        match value {
            IpcFrameReadError::Disconnected(message) => IpcError::FrameDecode(message),
            IpcFrameReadError::Malformed(err) => err,
        }
    }
}

pub async fn read_framed_message<R>(
    reader: &mut R,
    max_frame_len: usize,
) -> Result<Vec<u8>, IpcError>
where
    R: AsyncRead + Unpin,
{
    read_framed_message_checked(reader, max_frame_len)
        .await
        .map_err(IpcError::from)
}

pub async fn read_framed_message_checked<R>(
    reader: &mut R,
    max_frame_len: usize,
) -> Result<Vec<u8>, IpcFrameReadError>
where
    R: AsyncRead + Unpin,
{
    let len = match reader.read_u32().await {
        Ok(len) => len as usize,
        Err(err) if is_disconnect_io_error(&err) => {
            return Err(IpcFrameReadError::Disconnected(err.to_string()));
        }
        Err(err) => {
            return Err(IpcFrameReadError::Malformed(IpcError::FrameDecode(
                err.to_string(),
            )))
        }
    };
    if len > max_frame_len {
        return Err(IpcFrameReadError::Malformed(IpcError::FrameDecode(
            format!("IPC frame length {len} exceeds max {max_frame_len}"),
        )));
    }
    let mut body = vec![0_u8; len];
    reader.read_exact(&mut body).await.map_err(|err| {
        if is_disconnect_io_error(&err) {
            IpcFrameReadError::Disconnected(err.to_string())
        } else {
            IpcFrameReadError::Malformed(IpcError::FrameDecode(err.to_string()))
        }
    })?;
    Ok(body)
}

fn is_disconnect_io_error(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        std::io::ErrorKind::UnexpectedEof
            | std::io::ErrorKind::ConnectionReset
            | std::io::ErrorKind::ConnectionAborted
            | std::io::ErrorKind::BrokenPipe
    )
}

pub async fn write_framed_message<W>(writer: &mut W, bytes: &[u8]) -> Result<(), IpcError>
where
    W: AsyncWrite + Unpin,
{
    write_framed_message_typed(writer, bytes)
        .await
        .map_err(|err| IpcError::FrameEncode(err.to_string()))
}

/// Write a length-prefixed frame, preserving the original `io::Error`.
pub async fn write_framed_message_typed<W>(
    writer: &mut W,
    bytes: &[u8],
) -> Result<(), std::io::Error>
where
    W: AsyncWrite + Unpin,
{
    if bytes.len() > u32::MAX as usize {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("IPC frame length {} exceeds u32::MAX", bytes.len()),
        ));
    }
    writer.write_u32(bytes.len() as u32).await?;
    writer.write_all(bytes).await?;
    writer.flush().await
}
