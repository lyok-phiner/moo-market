#[derive(Debug, thiserror::Error)]
pub enum MooError {
    #[error("invalid configuration: {0}")]
    InvalidConfig(String),

    #[error("OpenD connection failed: {0}")]
    ConnectFailed(String),

    #[error("OpenD is unavailable")]
    OpendUnavailable,

    #[error("OpenD is not ready: {0}")]
    OpendNotReady(String),

    #[error("request timed out")]
    Timeout,

    #[error("frame encode failed: {0}")]
    FrameEncode(String),

    #[error("frame decode failed: {0}")]
    FrameDecode(String),

    #[error("protobuf encode failed: {0}")]
    ProtobufEncode(String),

    #[error("protobuf decode failed: {0}")]
    ProtobufDecode(String),

    #[error("InitConnect failed: {0}")]
    InitConnectFailed(String),

    #[error("unexpected response: {0}")]
    UnexpectedResponse(String),

    #[error("unsupported protocol version: {0}")]
    UnsupportedProtocolVersion(String),

    #[error("persistence error: {0}")]
    PersistenceError(String),

    #[error("internal error: {0}")]
    Internal(String),

    #[error("service not provided: {0}")]
    ServiceNotProvided(String),
}

impl From<prost::DecodeError> for MooError {
    fn from(value: prost::DecodeError) -> Self {
        Self::ProtobufDecode(value.to_string())
    }
}

impl From<prost::EncodeError> for MooError {
    fn from(value: prost::EncodeError) -> Self {
        Self::ProtobufEncode(value.to_string())
    }
}
