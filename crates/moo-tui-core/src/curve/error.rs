use std::fmt;

/// Typed errors for curve data model and provider operations.
#[derive(Debug, Clone, PartialEq)]
pub enum CurveProviderError {
    UnknownSymbol,
    InvalidBenchmark,
    SessionUnavailable,
    DuplicateSessionIndex(u16),
    OutOfRangeSessionIndex(u16),
    InvalidNumericValue { session_index: u16 },
    InvariantViolation(String),
}

impl fmt::Display for CurveProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownSymbol => write!(f, "unknown symbol"),
            Self::InvalidBenchmark => write!(f, "invalid benchmark"),
            Self::SessionUnavailable => write!(f, "session unavailable"),
            Self::DuplicateSessionIndex(idx) => write!(f, "duplicate session index: {idx}"),
            Self::OutOfRangeSessionIndex(idx) => write!(f, "out-of-range session index: {idx}"),
            Self::InvalidNumericValue { session_index } => {
                write!(f, "invalid numeric value at index {session_index}")
            }
            Self::InvariantViolation(msg) => write!(f, "invariant violation: {msg}"),
        }
    }
}

impl std::error::Error for CurveProviderError {}
