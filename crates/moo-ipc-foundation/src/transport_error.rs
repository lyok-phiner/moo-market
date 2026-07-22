// Typed IPC transport errors preserving stage and `io::ErrorKind`.
//
// This replaces ad-hoc `String` errors in `send_recv` so that callers
// can classify failures without parsing message text.

/// The stage at which an IPC round-trip failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpcStage {
    Connect,
    Write,
    Read,
    Decode,
    Encode,
    ResponseValidation,
}

impl std::fmt::Display for IpcStage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Connect => write!(f, "connect"),
            Self::Write => write!(f, "write"),
            Self::Read => write!(f, "read"),
            Self::Decode => write!(f, "decode"),
            Self::Encode => write!(f, "encode"),
            Self::ResponseValidation => write!(f, "response_validation"),
        }
    }
}

/// A typed IPC transport error.
#[derive(Debug)]
pub enum IpcTransportError {
    /// Socket-level I/O error (connect, read, or write).
    Io {
        stage: IpcStage,
        kind: std::io::ErrorKind,
        message: String,
    },
    /// Unexpected EOF during read — remote side closed connection.
    UnexpectedEof { stage: IpcStage },
    /// Codec encode/decode failure.
    Codec { stage: IpcStage, message: String },
    /// Response was a valid IPC message but not the expected variant.
    UnexpectedResponse { detail: String },
}

impl std::fmt::Display for IpcTransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io {
                stage,
                kind,
                message,
            } => {
                write!(f, "IPC {stage} I/O error ({kind:?}): {message}")
            }
            Self::UnexpectedEof { stage } => {
                write!(f, "IPC {stage}: unexpected EOF (connection lost)")
            }
            Self::Codec { stage, message } => {
                write!(f, "IPC {stage} codec error: {message}")
            }
            Self::UnexpectedResponse { detail } => {
                write!(f, "IPC unexpected response: {detail}")
            }
        }
    }
}

impl std::error::Error for IpcTransportError {}

impl IpcTransportError {
    /// Whether this error represents a connection-class failure.
    pub fn is_connection_lost(&self) -> bool {
        match self {
            Self::UnexpectedEof { .. } => true,
            Self::Io { kind, .. } => matches!(
                kind,
                std::io::ErrorKind::ConnectionRefused
                    | std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::ConnectionAborted
                    | std::io::ErrorKind::BrokenPipe
                    | std::io::ErrorKind::NotConnected
            ),
            _ => false,
        }
    }

    /// Create from an `io::Error` at the given stage, correctly classifying EOF.
    pub fn from_io(stage: IpcStage, err: std::io::Error) -> Self {
        if err.kind() == std::io::ErrorKind::UnexpectedEof {
            Self::UnexpectedEof { stage }
        } else {
            Self::Io {
                stage,
                kind: err.kind(),
                message: err.to_string(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_refused_is_connection_lost() {
        let err = IpcTransportError::Io {
            stage: IpcStage::Connect,
            kind: std::io::ErrorKind::ConnectionRefused,
            message: "refused".into(),
        };
        assert!(err.is_connection_lost());
    }

    #[test]
    fn unexpected_eof_is_connection_lost() {
        let err = IpcTransportError::UnexpectedEof {
            stage: IpcStage::Read,
        };
        assert!(err.is_connection_lost());
    }

    #[test]
    fn broken_pipe_is_connection_lost() {
        let err = IpcTransportError::Io {
            stage: IpcStage::Write,
            kind: std::io::ErrorKind::BrokenPipe,
            message: "pipe".into(),
        };
        assert!(err.is_connection_lost());
    }

    #[test]
    fn connection_reset_is_connection_lost() {
        let err = IpcTransportError::Io {
            stage: IpcStage::Read,
            kind: std::io::ErrorKind::ConnectionReset,
            message: "reset".into(),
        };
        assert!(err.is_connection_lost());
    }

    #[test]
    fn not_connected_is_connection_lost() {
        let err = IpcTransportError::Io {
            stage: IpcStage::Write,
            kind: std::io::ErrorKind::NotConnected,
            message: "not connected".into(),
        };
        assert!(err.is_connection_lost());
    }

    #[test]
    fn codec_error_is_not_connection_lost() {
        let err = IpcTransportError::Codec {
            stage: IpcStage::Decode,
            message: "invalid json".into(),
        };
        assert!(!err.is_connection_lost());
    }

    #[test]
    fn unexpected_response_is_not_connection_lost() {
        let err = IpcTransportError::UnexpectedResponse {
            detail: "got request".into(),
        };
        assert!(!err.is_connection_lost());
    }

    #[test]
    fn permission_denied_is_not_connection_lost() {
        let err = IpcTransportError::Io {
            stage: IpcStage::Connect,
            kind: std::io::ErrorKind::PermissionDenied,
            message: "denied".into(),
        };
        assert!(!err.is_connection_lost());
    }

    #[test]
    fn from_io_classifies_eof() {
        let io_err = std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "eof");
        let err = IpcTransportError::from_io(IpcStage::Read, io_err);
        assert!(matches!(err, IpcTransportError::UnexpectedEof { .. }));
        assert!(err.is_connection_lost());
    }

    #[test]
    fn display_includes_stage() {
        let err = IpcTransportError::Io {
            stage: IpcStage::Connect,
            kind: std::io::ErrorKind::ConnectionRefused,
            message: "refused".into(),
        };
        let s = err.to_string();
        assert!(s.contains("connect"));
        assert!(s.contains("ConnectionRefused"));
    }
}
