#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum DiagnosticExitCode {
    Pass = 0,
    InvalidArgument = 2,
    ConfigError = 3,
    ConnectionError = 4,
    ProtocolError = 5,
    DecodeError = 6,
    PermissionError = 7,
    QuotaError = 8,
    EmptyData = 9,
    Timeout = 10,
    ValidationError = 11,
    PipelineMismatch = 12,
    Unsupported = 13,
    InternalError = 14,
}

impl DiagnosticExitCode {
    pub const fn code(self) -> i32 {
        self as i32
    }
}
