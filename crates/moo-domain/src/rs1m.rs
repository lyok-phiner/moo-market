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
        if normalized.is_empty()
            || !normalized
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
        {
            return Err(DomainError::InvalidSymbol {
                value: value.as_ref().to_string(),
            });
        }
        Ok(Self(normalized))
    }

    /// Strict canonical market-qualified parse: exactly `"<MARKET>.<CODE>"`.
    ///
    /// This is the production identity contract for the RS1m path. Bare codes
    /// such as `"QQQ"` are rejected here; they are only acceptable at an
    /// explicit-market boundary (see `canonical_symbol` in the application
    /// layer). The market must be non-empty ASCII letters; the code must be
    /// non-empty ASCII alphanumeric with optional `-`/`_`. Leading zeros in
    /// numeric codes (e.g. `"HK.00700"`) are preserved.
    pub fn parse_qualified(value: impl AsRef<str>) -> Result<Self, DomainError> {
        let raw = value.as_ref();
        let normalized = raw.trim().to_ascii_uppercase();
        let mut parts = normalized.split('.');
        let market = parts.next().unwrap_or("");
        let code = parts.next().unwrap_or("");
        if normalized.is_empty()
            || parts.next().is_some() // more than one separator
            || market.is_empty()
            || code.is_empty()
            || !market.chars().all(|ch| ch.is_ascii_alphabetic())
            || !code
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
        {
            return Err(DomainError::SymbolNotCanonical {
                value: raw.trim().to_string(),
            });
        }
        Ok(Self(normalized))
    }

    /// True when the stored form is canonical `"<MARKET>.<CODE>"`.
    pub fn is_qualified(&self) -> bool {
        Self::parse_qualified(&self.0).is_ok()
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

/// UTC timestamp identifying the start of a one-minute interval.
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
    pub minute_ts: UtcMillis,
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
        minute_ts: UtcMillis,
        session_id: impl Into<String>,
        open: f64,
        high: f64,
        low: f64,
        close: f64,
        volume: i64,
    ) -> Result<Self, DomainError> {
        let values = [open, high, low, close];
        if values.iter().any(|value| !value.is_finite()) {
            return Err(DomainError::InvalidOneMinuteBar {
                reason: "OHLC must be finite",
            });
        }
        if values.iter().any(|value| *value <= 0.0) {
            return Err(DomainError::InvalidOneMinuteBar {
                reason: "OHLC must be positive",
            });
        }
        if volume < 0 {
            return Err(DomainError::InvalidOneMinuteBar {
                reason: "volume must be nonnegative",
            });
        }
        if minute_ts.as_unix_millis().rem_euclid(60_000) != 0 {
            return Err(DomainError::InvalidOneMinuteBar {
                reason: "minute timestamp is not minute-aligned",
            });
        }
        if high < open || high < close || high < low {
            return Err(DomainError::InvalidOneMinuteBar {
                reason: "high is below an OHLC value",
            });
        }
        if low > open || low > close || low > high {
            return Err(DomainError::InvalidOneMinuteBar {
                reason: "low is above an OHLC value",
            });
        }
        let session_id = session_id.into();
        if session_id.trim().is_empty() {
            return Err(DomainError::InvalidOneMinuteBar {
                reason: "session identity is empty",
            });
        }
        Ok(Self {
            symbol,
            minute_ts,
            session_id,
            open,
            high,
            low,
            close,
            volume: volume as u64,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize)]
pub struct Rs1mValue(f64);

impl Rs1mValue {
    pub fn try_new(value: f64) -> Result<Self, DomainError> {
        if value.is_finite() {
            Ok(Self(value))
        } else {
            Err(DomainError::NonFiniteRs1mValue)
        }
    }
    pub const fn as_decimal(self) -> f64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RS1mSampleStatus {
    Valid,
    /// Tracked bar may still arrive for an open minute.
    PendingTrackedBar,
    /// Benchmark bar may still arrive for an open minute.
    PendingBenchmarkBar,
    MissingTrackedBar,
    MissingBenchmarkBar,
    MissingBothBars,
    MismatchedMinute,
    InvalidTrackedBar,
    InvalidBenchmarkBar,
    InvalidPriorClose,
    SessionBoundaryReset,
    OutsideSession,
}

impl RS1mSampleStatus {
    /// Classify a status for rendering and diagnostics.
    ///
    /// Only `Valid` samples may be drawn as curve points; `Pending` minutes
    /// may still be completed; `Missing` minutes are finally absent; `Invalid`
    /// samples carry data that violates the sample contract.
    pub fn render_class(self) -> SampleRenderClass {
        match self {
            Self::Valid => SampleRenderClass::Valid,
            Self::PendingTrackedBar | Self::PendingBenchmarkBar => SampleRenderClass::Pending,
            Self::MissingTrackedBar
            | Self::MissingBenchmarkBar
            | Self::MissingBothBars
            | Self::OutsideSession => SampleRenderClass::Missing,
            Self::MismatchedMinute
            | Self::InvalidTrackedBar
            | Self::InvalidBenchmarkBar
            | Self::InvalidPriorClose
            | Self::SessionBoundaryReset => SampleRenderClass::Invalid,
        }
    }

    /// A sample is renderable as a curve point only when it is `Valid`.
    pub fn is_renderable(self) -> bool {
        self.render_class() == SampleRenderClass::Valid
    }
}

/// Renderability / quality classification of an RS1m sample status.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum SampleRenderClass {
    /// A valid, finite sample that may be drawn as a curve point.
    Valid,
    /// The minute is open and may still be completed by a late bar.
    Pending,
    /// The minute is closed and the data is finally absent.
    Missing,
    /// Data exists but violates the sample contract.
    Invalid,
}

/// How an RS1m sample was produced.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub enum SampleSourceKind {
    /// Completed-bar rollover on the live path (arrival-order symmetric).
    LiveRollover,
    /// Reserved for future explicit late-event handling; not produced today.
    LateRecovery,
    /// Recompute via the explicit corrected-bar path.
    Correction,
    /// Current-session historical minute bars reconstructed from the
    /// authoritative intraday data source (K_1M / GetKL / UpdateKL).
    HistoricalReconstruction,
    /// Reserved for future batch computation.
    Batch,
}

impl Default for SampleSourceKind {
    fn default() -> Self {
        Self::LiveRollover
    }
}

/// Quality metadata attached to every RS1m sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RS1mSampleQuality {
    /// How the sample was produced.
    pub source_kind: SampleSourceKind,
    /// True when the sample recomputed an already-Computed pair.
    pub recomputed: bool,
    /// True when this insert replaced a previously stored sample for the same
    /// (symbol, minute).
    pub replaced_previous: bool,
}

impl Default for RS1mSampleQuality {
    fn default() -> Self {
        Self {
            source_kind: SampleSourceKind::LiveRollover,
            recomputed: false,
            replaced_previous: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RS1mSample {
    pub symbol: Symbol,
    pub benchmark: Symbol,
    pub minute_ts: UtcMillis,
    pub value: Option<Rs1mValue>,
    pub symbol_return: Option<f64>,
    pub benchmark_return: Option<f64>,
    pub status: RS1mSampleStatus,
    /// Quality metadata for this sample (source kind, recompute, replace).
    pub quality: RS1mSampleQuality,
}

impl RS1mSample {
    pub(crate) fn valid(
        symbol: Symbol,
        benchmark: Symbol,
        minute_ts: UtcMillis,
        symbol_return: f64,
        benchmark_return: f64,
        value: Rs1mValue,
    ) -> Self {
        Self {
            symbol,
            benchmark,
            minute_ts,
            value: Some(value),
            symbol_return: Some(symbol_return),
            benchmark_return: Some(benchmark_return),
            status: RS1mSampleStatus::Valid,
            quality: RS1mSampleQuality::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bar(symbol: &str, open: f64, close: f64) -> OneMinuteBar {
        OneMinuteBar::try_new(
            Symbol::parse(symbol).unwrap(),
            UtcMillis::from_unix_millis(60_000),
            "session",
            open,
            open.max(close),
            open.min(close),
            close,
            1,
        )
        .unwrap()
    }
    #[test]
    fn symbol_normalizes_and_compares_canonically() {
        assert_eq!(
            Symbol::parse(" qqq ").unwrap(),
            Symbol::parse("QQQ").unwrap()
        );
    }
    #[test]
    fn symbol_rejects_empty_and_invalid_values() {
        assert!(Symbol::parse(" ").is_err());
        assert!(Symbol::parse("A B").is_err());
    }
    #[test]
    fn qualified_parse_accepts_canonical_us_form() {
        let sym = Symbol::parse_qualified("US.AAPL").unwrap();
        assert_eq!(sym.as_str(), "US.AAPL");
        assert!(sym.is_qualified());
    }
    #[test]
    fn qualified_parse_normalizes_case_and_whitespace() {
        assert_eq!(
            Symbol::parse_qualified(" us.aapl ").unwrap().as_str(),
            "US.AAPL"
        );
        assert_eq!(
            Symbol::parse_qualified("Us.Aapl").unwrap().as_str(),
            "US.AAPL"
        );
    }
    #[test]
    fn qualified_parse_preserves_numeric_code_leading_zeros() {
        assert_eq!(
            Symbol::parse_qualified("HK.00700").unwrap().as_str(),
            "HK.00700"
        );
        assert_eq!(
            Symbol::parse_qualified("US.123").unwrap().as_str(),
            "US.123"
        );
    }
    #[test]
    fn qualified_parse_rejects_bare_and_malformed_input() {
        // Bare code without market context is not canonical.
        assert!(Symbol::parse_qualified("QQQ").is_err());
        assert!(!Symbol::parse_qualified("QQQ")
            .unwrap_or_else(|_| Symbol::parse("QQQ").unwrap())
            .is_qualified());
        // Empty market / empty code.
        assert!(Symbol::parse_qualified(".AAPL").is_err());
        assert!(Symbol::parse_qualified("US.").is_err());
        // More than one separator.
        assert!(Symbol::parse_qualified("US.AAPL.X").is_err());
        // Whitespace inside.
        assert!(Symbol::parse_qualified("US.A B").is_err());
        // Numeric market is not canonical.
        assert!(Symbol::parse_qualified("123.AAPL").is_err());
        // Empty input.
        assert!(Symbol::parse_qualified("").is_err());
    }
    #[test]
    fn qualified_parse_allows_dashes_and_underscores_in_code() {
        assert_eq!(
            Symbol::parse_qualified("US.BRKB").unwrap().as_str(),
            "US.BRKB"
        );
        assert_eq!(
            Symbol::parse_qualified("US.BRK-B").unwrap().as_str(),
            "US.BRK-B"
        );
        assert_eq!(
            Symbol::parse_qualified("US.A_B").unwrap().as_str(),
            "US.A_B"
        );
    }
    #[test]
    fn qualified_roundtrip_is_stable() {
        let sym = Symbol::parse_qualified("US.QQQ").unwrap();
        assert_eq!(Symbol::parse_qualified(sym.as_str()).unwrap(), sym);
        assert!(sym.is_qualified());
    }
    #[test]
    fn valid_bar_is_accepted() {
        assert_eq!(bar("aapl", 10.0, 11.0).symbol.as_str(), "AAPL");
    }
    #[test]
    fn bar_rejects_invalid_values() {
        let s = Symbol::parse("AAPL").unwrap();
        assert!(OneMinuteBar::try_new(
            s.clone(),
            UtcMillis::from_unix_millis(1),
            "s",
            1.0,
            2.0,
            1.0,
            1.5,
            1
        )
        .is_err());
        assert!(OneMinuteBar::try_new(
            s.clone(),
            UtcMillis::from_unix_millis(0),
            "s",
            0.0,
            2.0,
            1.0,
            1.5,
            1
        )
        .is_err());
        assert!(OneMinuteBar::try_new(
            s,
            UtcMillis::from_unix_millis(0),
            "s",
            1.0,
            2.0,
            1.0,
            1.5,
            -1
        )
        .is_err());
    }
    #[test]
    fn sample_statuses_retain_identity_and_minute() {
        let symbol = Symbol::parse("AAPL").unwrap();
        let benchmark = Symbol::parse("QQQ").unwrap();
        let value = Rs1mValue::try_new(0.01).unwrap();
        let sample = RS1mSample::valid(
            symbol.clone(),
            benchmark.clone(),
            UtcMillis::from_unix_millis(60_000),
            0.01,
            0.0,
            value,
        );
        assert_eq!(sample.status, RS1mSampleStatus::Valid);
        assert_eq!(sample.symbol, symbol);
        assert_eq!(sample.benchmark, benchmark);
        assert_eq!(sample.minute_ts.as_unix_millis(), 60_000);
        assert_ne!(sample.status, RS1mSampleStatus::MissingBenchmarkBar);
    }
    #[test]
    fn rs_value_rejects_non_finite() {
        assert!(Rs1mValue::try_new(f64::NAN).is_err());
        assert!(Rs1mValue::try_new(f64::INFINITY).is_err());
    }
}
