pub use moo_ipc_foundation::{IpcStage, IpcTransportError};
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
