use std::sync::Arc;

use tokio::{io::AsyncWrite, sync::Mutex};

use crate::{
    ipc::{write_framed_message, IpcCodec, IpcEvent, IpcMessage, IpcResponse},
    MooError,
};

#[allow(dead_code)]
pub(crate) async fn write_event<W>(
    writer: &Arc<Mutex<W>>,
    codec: &dyn IpcCodec,
    event: IpcEvent,
) -> Result<(), MooError>
where
    W: AsyncWrite + Unpin,
{
    let message = IpcMessage::Event(event);
    let bytes = codec.encode(&message)?;
    let mut writer = writer.lock().await;
    write_framed_message(&mut *writer, &bytes).await
}

#[allow(dead_code)]
pub(crate) async fn write_response<W>(
    writer: &Arc<Mutex<W>>,
    codec: &dyn IpcCodec,
    response: IpcResponse,
) -> Result<(), MooError>
where
    W: AsyncWrite + Unpin,
{
    let message = IpcMessage::Response(response);
    let bytes = codec.encode(&message)?;
    let mut writer = writer.lock().await;
    write_framed_message(&mut *writer, &bytes).await
}
