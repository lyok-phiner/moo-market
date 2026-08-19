//! Normalized native Moomoo candle values for a regular trading session.

use crate::{DomainError, MinuteIndex, SessionId, Symbol};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CanonicalCandle {
    pub symbol: Symbol,
    pub session: SessionId,
    pub minute: MinuteIndex,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: u64,
    pub turnover: Option<f64>,
}

impl CanonicalCandle {
    #[allow(clippy::too_many_arguments)]
    pub fn try_new(
        symbol: Symbol,
        session: SessionId,
        minute: MinuteIndex,
        open: f64,
        high: f64,
        low: f64,
        close: f64,
        volume: u64,
        turnover: Option<f64>,
    ) -> Result<Self, DomainError> {
        let values = [open, high, low];
        if values
            .iter()
            .any(|value| !value.is_finite() || *value <= 0.0)
            || !close.is_finite()
            || close <= 0.0
            || high < open
            || high < low
            || high < close
            || low > open
            || low > close
        {
            return Err(DomainError::InvalidCandle {
                reason: "OHLC must be finite, positive, and internally consistent",
            });
        }
        if turnover.is_some_and(|value| !value.is_finite() || value < 0.0) {
            return Err(DomainError::InvalidCandle {
                reason: "turnover must be finite and nonnegative",
            });
        }
        Ok(Self {
            symbol,
            session,
            minute,
            open,
            high,
            low,
            close,
            volume,
            turnover,
        })
    }
}
