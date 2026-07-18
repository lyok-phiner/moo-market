#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorClass {
    Configuration,
    Connection,
    Timeout,
    Protocol,
    Persistence,
    Validation,
    RateLimit,
    Internal,
}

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

    #[error("watchlist group name must not be empty")]
    WatchlistInvalidGroupName,

    #[error("watchlist group not found: {0}")]
    WatchlistGroupNotFound(String),

    #[error("watchlist group is ambiguous: {0}")]
    WatchlistGroupAmbiguous(String),

    #[error("watchlist system group is read-only: {0}")]
    WatchlistSystemGroupReadOnly(String),

    #[error("watchlist security list must not be empty")]
    WatchlistEmptySecurityList,

    #[error("watchlist request contains duplicate security: {0}")]
    WatchlistDuplicateSecurity(String),

    #[error("invalid watchlist group type: {0}")]
    WatchlistInvalidGroupType(i32),

    #[error("watchlist group is not configured")]
    WatchlistGroupNotConfigured,

    #[error("rate-limited: {0}")]
    RateLimited(String),
}

impl MooError {
    pub fn class(&self) -> ErrorClass {
        match self {
            Self::InvalidConfig(_) => ErrorClass::Configuration,
            Self::ConnectFailed(_) | Self::OpendUnavailable | Self::OpendNotReady(_) => {
                ErrorClass::Connection
            }
            Self::Timeout => ErrorClass::Timeout,
            Self::FrameEncode(_)
            | Self::FrameDecode(_)
            | Self::ProtobufEncode(_)
            | Self::ProtobufDecode(_)
            | Self::InitConnectFailed(_)
            | Self::UnexpectedResponse(_)
            | Self::UnsupportedProtocolVersion(_) => ErrorClass::Protocol,
            Self::PersistenceError(_) => ErrorClass::Persistence,
            Self::WatchlistInvalidGroupName
            | Self::WatchlistGroupNotFound(_)
            | Self::WatchlistGroupAmbiguous(_)
            | Self::WatchlistSystemGroupReadOnly(_)
            | Self::WatchlistEmptySecurityList
            | Self::WatchlistDuplicateSecurity(_)
            | Self::WatchlistInvalidGroupType(_)
            | Self::WatchlistGroupNotConfigured => ErrorClass::Validation,
            Self::RateLimited(_) => ErrorClass::RateLimit,
            Self::Internal(_) | Self::ServiceNotProvided(_) => ErrorClass::Internal,
        }
    }

    pub fn is_retryable(&self) -> bool {
        matches!(
            self.class(),
            ErrorClass::Connection | ErrorClass::Timeout | ErrorClass::RateLimit
        )
    }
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
