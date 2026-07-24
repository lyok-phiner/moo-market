use crate::DomainError;
use std::fmt;

/// Canonical RS1m symbol value. Symbols are trimmed and upper-cased at creation.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub struct Symbol(String);

impl Symbol {
    pub fn parse(value: impl AsRef<str>) -> Result<Self, DomainError> {
        let normalized = value.as_ref().trim().to_ascii_uppercase();
        if normalized.is_empty() {
            return Err(DomainError::InvalidSymbol {
                value: value.as_ref().to_string(),
            });
        }
        if !normalized
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
        {
            return Err(DomainError::InvalidSymbol {
                value: value.as_ref().to_string(),
            });
        }
        Ok(Self(normalized))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// UTC timestamp represented as milliseconds since Unix epoch.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct UtcMillis(i64);

impl UtcMillis {
    pub const fn from_unix_millis(value: i64) -> Self {
        Self(value)
    }
    pub const fn as_unix_millis(self) -> i64 {
        self.0
    }
}

/// Immutable canonical one-minute OHLCV bar.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct OneMinuteBar {
    pub symbol: Symbol,
    pub timestamp: UtcMillis,
    pub session_id: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: u64,
}

impl OneMinuteBar {
    #[allow(clippy::too_many_arguments)]
    pub fn try_new(
        symbol: Symbol,
        timestamp: UtcMillis,
        session_id: impl Into<String>,
        open: f64,
        high: f64,
        low: f64,
        close: f64,
        volume: i64,
    ) -> Result<Self, DomainError> {
        let values = [open, high, low, close];
        if values.iter().any(|value| !value.is_finite()) {
            return Err(DomainError::InvalidBar {
                reason: "OHLC must be finite",
            });
        }
        if volume < 0 {
            return Err(DomainError::InvalidBar {
                reason: "volume must be nonnegative",
            });
        }
        if high < open.max(close).max(low) {
            return Err(DomainError::InvalidBar {
                reason: "high is below an OHLC value",
            });
        }
        if low > open.min(close).min(high) {
            return Err(DomainError::InvalidBar {
                reason: "low is above an OHLC value",
            });
        }
        let session_id = session_id.into();
        if session_id.trim().is_empty() {
            return Err(DomainError::InvalidBar {
                reason: "session identity is empty",
            });
        }
        Ok(Self {
            symbol,
            timestamp,
            session_id,
            open,
            high,
            low,
            close,
            volume: volume as u64,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RS1mSampleStatus {
    Valid,
    MissingSymbolBar,
    MissingBenchmarkBar,
    InvalidPriorClose,
    SessionBoundaryReset,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RS1mSample {
    pub symbol: Symbol,
    pub benchmark: Symbol,
    pub timestamp: UtcMillis,
    pub symbol_return: Option<f64>,
    pub benchmark_return: Option<f64>,
    pub rs1m: Option<f64>,
    pub status: RS1mSampleStatus,
}

impl RS1mSample {
    pub fn valid(
        symbol: Symbol,
        benchmark: Symbol,
        timestamp: UtcMillis,
        symbol_return: f64,
        benchmark_return: f64,
        rs1m: f64,
    ) -> Self {
        Self {
            symbol,
            benchmark,
            timestamp,
            symbol_return: Some(symbol_return),
            benchmark_return: Some(benchmark_return),
            rs1m: Some(rs1m),
            status: RS1mSampleStatus::Valid,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbol_normalizes_and_compares_canonically() {
        let a = Symbol::parse(" qqq ").unwrap();
        let b = Symbol::parse("QQQ").unwrap();
        assert_eq!(a, b);
        assert_eq!(a.as_str(), "QQQ");
    }

    #[test]
    fn symbol_rejects_empty_and_invalid_values() {
        assert!(matches!(
            Symbol::parse("  "),
            Err(DomainError::InvalidSymbol { .. })
        ));
        assert!(matches!(
            Symbol::parse("A B"),
            Err(DomainError::InvalidSymbol { .. })
        ));
    }

    #[test]
    fn valid_bar_is_accepted_and_contract_is_immutable_by_api() {
        let bar = OneMinuteBar::try_new(
            Symbol::parse("aapl").unwrap(),
            UtcMillis::from_unix_millis(1_700_000_000_000),
            "2023-11-14",
            10.0,
            12.0,
            9.0,
            11.0,
            100,
        )
        .unwrap();
        assert_eq!(bar.symbol.as_str(), "AAPL");
    }

    #[test]
    fn invalid_bar_values_are_rejected() {
        let symbol = Symbol::parse("AAPL").unwrap();
        assert!(OneMinuteBar::try_new(
            symbol.clone(),
            UtcMillis::from_unix_millis(0),
            "s",
            1.0,
            0.5,
            0.8,
            1.0,
            1
        )
        .is_err());
        assert!(OneMinuteBar::try_new(
            symbol.clone(),
            UtcMillis::from_unix_millis(0),
            "s",
            1.0,
            2.0,
            1.5,
            1.0,
            1
        )
        .is_err());
        assert!(OneMinuteBar::try_new(
            symbol,
            UtcMillis::from_unix_millis(0),
            "s",
            1.0,
            2.0,
            0.5,
            1.0,
            -1
        )
        .is_err());
    }

    #[test]
    fn sample_statuses_and_identity_are_explicit() {
        let symbol = Symbol::parse("AAPL").unwrap();
        let benchmark = Symbol::parse("QQQ").unwrap();
        let sample = RS1mSample::valid(
            symbol.clone(),
            benchmark.clone(),
            UtcMillis::from_unix_millis(60_000),
            0.01,
            0.02,
            -0.01,
        );
        assert_eq!(sample.status, RS1mSampleStatus::Valid);
        assert_eq!(sample.symbol, symbol);
        assert_eq!(sample.benchmark, benchmark);
        assert_eq!(sample.timestamp.as_unix_millis(), 60_000);
        let missing = RS1mSample {
            symbol,
            benchmark,
            timestamp: sample.timestamp,
            symbol_return: None,
            benchmark_return: None,
            rs1m: None,
            status: RS1mSampleStatus::MissingBenchmarkBar,
        };
        assert_ne!(sample.status, missing.status);
    }
}
