use std::fmt;

/// Internal callback event produced by the OpenD callback adapter.
/// No OpenD SDK types leave this boundary.
#[derive(Debug, Clone, PartialEq)]
pub enum CallbackEvent {
    /// A subscription was acknowledged (subscribed or unsubscribed).
    SubscriptionAck {
        security: String,
        sub_type: String,
        success: bool,
    },
    /// New market data push received.
    PushData {
        security: String,
        sub_type: String,
        data: Vec<u8>,
    },
    /// Connection status changed.
    ConnectionStatus { connected: bool, message: String },
    /// An error occurred during callback processing.
    Error { message: String },
}

impl fmt::Display for CallbackEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SubscriptionAck {
                security,
                sub_type,
                success,
            } => {
                write!(
                    f,
                    "SubscriptionAck({security}, {sub_type}, success={success})"
                )
            }
            Self::PushData {
                security,
                sub_type,
                data,
            } => {
                write!(f, "PushData({security}, {sub_type}, {} bytes)", data.len())
            }
            Self::ConnectionStatus { connected, message } => {
                write!(f, "ConnectionStatus(connected={connected}, {message})")
            }
            Self::Error { message } => write!(f, "Error({message})"),
        }
    }
}
