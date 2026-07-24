use crate::opend_connection::state::ConnectionState;
use std::fmt;

#[derive(Debug, Clone)]
pub enum ConnectionError {
    InitFailed {
        message: String,
    },
    NotConnected {
        state: ConnectionState,
    },
    AlreadyConnected {
        state: ConnectionState,
    },
    AlreadyDisconnected,
    ReconnectFailed {
        message: String,
    },
    TransportError {
        message: String,
    },
    Timeout {
        operation: &'static str,
        duration_ms: u64,
    },
    Shutdown,
}

impl fmt::Display for ConnectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InitFailed { message } => write!(f, "OpenD init failed: {message}"),
            Self::NotConnected { state } => write!(f, "not connected (state={state})"),
            Self::AlreadyConnected { state } => write!(f, "already connected (state={state})"),
            Self::AlreadyDisconnected => write!(f, "already disconnected"),
            Self::ReconnectFailed { message } => write!(f, "reconnect failed: {message}"),
            Self::TransportError { message } => write!(f, "transport error: {message}"),
            Self::Timeout {
                operation,
                duration_ms,
            } => write!(f, "{operation} timed out after {duration_ms}ms"),
            Self::Shutdown => write!(f, "connection layer is shut down"),
        }
    }
}

impl std::error::Error for ConnectionError {}

impl From<ConnectionError> for String {
    fn from(e: ConnectionError) -> String {
        e.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_displays_message() {
        let err = ConnectionError::InitFailed {
            message: "bad handshake".into(),
        };
        assert_eq!(err.to_string(), "OpenD init failed: bad handshake");
    }

    #[test]
    fn not_connected_mentions_state() {
        let err = ConnectionError::NotConnected {
            state: ConnectionState::Idle,
        };
        assert!(err.to_string().contains("Idle"));
    }

    #[test]
    fn string_conversion_works() {
        let s: String = ConnectionError::Shutdown.into();
        assert_eq!(s, "connection layer is shut down");
    }
}
