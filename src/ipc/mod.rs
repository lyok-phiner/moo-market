pub mod codec;
pub mod frame;
pub mod message;
pub mod server;
pub mod session;

pub use codec::{IpcCodec, JsonIpcCodec};
pub use frame::{
    read_framed_message, read_framed_message_checked, write_framed_message, IpcFrameReadError,
    DEFAULT_MAX_FRAME_LEN,
};
pub use message::{IpcMessage, IpcRequest, IpcResponse};
pub use server::{IpcServer, IpcServerConfig};
pub use session::{serve_connection, serve_connection_with_codec};
