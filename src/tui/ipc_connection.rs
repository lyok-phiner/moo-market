//! Private TUI adapter for one typed daemon IPC request/response exchange.
//!
//! This layer owns only the TUI-facing connection mechanism boundary. Feature
//! callers construct requests, own their timeout and correlation policy, and
//! validate operation-specific responses themselves.

use crate::{
    ipc::{
        read_framed_message_checked, write_framed_message_typed, IpcCodec, IpcFrameReadError,
        IpcStage, DEFAULT_MAX_FRAME_LEN,
    },
    IpcMessage, IpcRequest, IpcResponse, IpcTransportError, JsonIpcCodec,
};

#[derive(Debug, Clone)]
pub(super) struct TuiIpcConnection {
    socket_path: String,
    codec: JsonIpcCodec,
}

impl TuiIpcConnection {
    pub(super) fn new(socket_path: impl Into<String>) -> Self {
        Self {
            socket_path: socket_path.into(),
            codec: JsonIpcCodec,
        }
    }

    /// Execute one fully constructed request, preserving the existing typed
    /// transport stage and I/O-kind classifications. Feature callers own the
    /// request identity, timeout, and response interpretation.
    pub(super) async fn exchange(
        &self,
        request: IpcRequest,
    ) -> Result<IpcResponse, IpcTransportError> {
        use tokio::net::UnixStream;

        let stream = UnixStream::connect(&self.socket_path)
            .await
            .map_err(|error| IpcTransportError::from_io(IpcStage::Connect, error))?;
        let (mut reader, mut writer) = stream.into_split();
        let bytes = self
            .codec
            .encode(&IpcMessage::Request(request))
            .map_err(|error| IpcTransportError::Codec {
                stage: IpcStage::Encode,
                message: error.to_string(),
            })?;
        write_framed_message_typed(&mut writer, &bytes)
            .await
            .map_err(|error| IpcTransportError::from_io(IpcStage::Write, error))?;

        let bytes = read_framed_message_checked(&mut reader, DEFAULT_MAX_FRAME_LEN)
            .await
            .map_err(|error| match error {
                IpcFrameReadError::Disconnected(_) => IpcTransportError::UnexpectedEof {
                    stage: IpcStage::Read,
                },
                IpcFrameReadError::Malformed(error) => IpcTransportError::Codec {
                    stage: IpcStage::Read,
                    message: error.to_string(),
                },
            })?;
        match self
            .codec
            .decode(&bytes)
            .map_err(|error| IpcTransportError::Codec {
                stage: IpcStage::Decode,
                message: error.to_string(),
            })? {
            IpcMessage::Response(response) => Ok(response),
            IpcMessage::Request(request) => Err(IpcTransportError::UnexpectedResponse {
                detail: format!("unexpected request: {request:?}"),
            }),
            IpcMessage::Event(_) => Err(IpcTransportError::UnexpectedResponse {
                detail: "unexpected event message".into(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ipc::IpcCodec, IpcMessage, Market, Security};
    use std::{path::PathBuf, time::Duration};

    fn socket_path(name: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "moo-tui-ipc-connection-{}-{}-{name}.sock",
            std::process::id(),
            nanos
        ))
    }

    #[tokio::test]
    async fn exchange_preserves_request_payload_and_response() {
        let socket = socket_path("round-trip");
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let expected = Security::new(Market::Us, "AAPL");
        let expected_for_server = expected.clone();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let bytes =
                crate::ipc::read_framed_message(&mut stream, crate::ipc::DEFAULT_MAX_FRAME_LEN)
                    .await
                    .unwrap();
            let request = JsonIpcCodec.decode(&bytes).unwrap();
            assert_eq!(
                request,
                IpcMessage::Request(IpcRequest::GetSymbolView {
                    request_id: Some(77),
                    symbol: expected_for_server,
                })
            );
            let response = IpcMessage::Response(IpcResponse::ConnectionError {
                message: "test response".into(),
            });
            let bytes = JsonIpcCodec.encode(&response).unwrap();
            crate::ipc::write_framed_message(&mut stream, &bytes)
                .await
                .unwrap();
        });

        let connection = TuiIpcConnection::new(socket.to_string_lossy().to_string());
        let response = connection
            .exchange(IpcRequest::GetSymbolView {
                request_id: Some(77),
                symbol: expected,
            })
            .await
            .unwrap();
        assert_eq!(
            response,
            IpcResponse::ConnectionError {
                message: "test response".into(),
            }
        );

        tokio::time::timeout(Duration::from_secs(1), server)
            .await
            .unwrap()
            .unwrap();
        std::fs::remove_file(socket).ok();
    }

    #[tokio::test]
    async fn exchange_preserves_typed_connect_error() {
        let socket = socket_path("missing");
        let error = TuiIpcConnection::new(socket.to_string_lossy().to_string())
            .exchange(IpcRequest::GetStatus {
                request_id: Some(78),
            })
            .await
            .unwrap_err();

        assert!(matches!(
            error,
            IpcTransportError::Io {
                stage: crate::IpcStage::Connect,
                ..
            }
        ));
        assert!(!error.to_string().is_empty());
    }
}
