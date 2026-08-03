pub mod codec;
pub mod frame;
mod handlers;
mod handlers_custom_groups;
mod handlers_feed_views;
mod handlers_market_breadth;
mod handlers_product_pilot;
mod handlers_resident_manifest;
mod handlers_response;
mod handlers_status;
mod handlers_subscriptions;
mod handlers_us_industry;
mod handlers_warm_bootstrap;
mod handlers_watchlist;
mod interest_helpers;
pub mod message;
pub mod product_compat;
pub mod server;
pub mod session;
pub mod transport_error;
mod writer;

pub use codec::{IpcCodec, JsonIpcCodec};
pub use frame::{
    read_framed_message, read_framed_message_checked, write_framed_message,
    write_framed_message_typed, IpcFrameReadError, DEFAULT_MAX_FRAME_LEN,
};
pub use message::{IpcEvent, IpcMessage, IpcRequest, IpcResponse};
pub use server::{IpcServer, IpcServerConfig};
pub use session::{serve_connection, serve_connection_with_codec};
pub use transport_error::{IpcStage, IpcTransportError};
