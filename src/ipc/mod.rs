pub mod codec;
pub mod frame;
pub mod message;
pub mod transport_error;

pub use codec::{IpcCodec, JsonIpcCodec};
pub use frame::{
    read_framed_message, read_framed_message_checked, write_framed_message,
    write_framed_message_typed, IpcFrameReadError, DEFAULT_MAX_FRAME_LEN,
};
pub use message::{IpcEvent, IpcMessage, IpcRequest, IpcResponse};
pub use transport_error::{IpcStage, IpcTransportError};

/// Terminal status of an explicit static metadata refresh (P192).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StaticMetadataRefreshStatus {
    Success,
    RateLimited,
    Failed,
}
