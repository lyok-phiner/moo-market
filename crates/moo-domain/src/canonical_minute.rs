//! Stage-1/2 canonical minute-series identity and lossless OHLCV scaffolding.

use crate::{Security, TimelineDatasetKey, TimelineInterval};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CanonicalOhlcvBar {
    pub symbol: Security,
    pub minute_ts: crate::UtcMillis,
    pub session_id: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct CanonicalSeriesKey {
    pub symbol: Security,
    pub market_session: String,
    pub interval: TimelineInterval,
}
impl CanonicalSeriesKey {
    pub fn from_timeline_key(key: &TimelineDatasetKey) -> Self {
        Self {
            symbol: key.symbol.clone(),
            market_session: key.requested_trading_date.clone(),
            interval: key.interval.clone(),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct CanonicalMinuteRevision {
    pub completed_revision: u64,
    pub live_revision: u64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CanonicalSessionState {
    Live,
    SessionClosed,
    Historical,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CanonicalProvenanceTrust {
    Canonical,
    LegacyPrivate,
    Unknown,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CanonicalMinuteProvenance {
    pub external_source: String,
    pub normalization_version: String,
    pub source_generation: u64,
    pub source_request: Option<String>,
    pub trust: CanonicalProvenanceTrust,
}
impl CanonicalMinuteProvenance {
    pub fn timeline(source: impl Into<String>, generation: u64) -> Self {
        Self {
            external_source: source.into(),
            normalization_version: "timeline-normalization-v1".into(),
            source_generation: generation,
            source_request: None,
            trust: CanonicalProvenanceTrust::Canonical,
        }
    }
}
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CanonicalFormingBar {
    pub symbol: Security,
    pub market_session: String,
    pub interval: TimelineInterval,
    pub minute_identity: String,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: u64,
    pub first_update_ts: crate::UtcMillis,
    pub last_update_ts: crate::UtcMillis,
}

impl CanonicalFormingBar {
    pub fn first(
        symbol: Security,
        market_session: impl Into<String>,
        minute_identity: impl Into<String>,
        price: f64,
        volume: u64,
        update_ts: crate::UtcMillis,
    ) -> Self {
        Self {
            symbol,
            market_session: market_session.into(),
            interval: TimelineInterval::OneMinute,
            minute_identity: minute_identity.into(),
            open: price,
            high: price,
            low: price,
            close: price,
            volume,
            first_update_ts: update_ts,
            last_update_ts: update_ts,
        }
    }

    pub fn update(&mut self, price: f64, volume: u64, update_ts: crate::UtcMillis) {
        self.high = self.high.max(price);
        self.low = self.low.min(price);
        self.close = price;
        self.volume = volume;
        self.last_update_ts = update_ts;
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CanonicalCompletedSeries {
    pub meta: CanonicalMinuteSeriesMeta,
    pub bars: Vec<CanonicalOhlcvBar>,
}
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CanonicalMinuteSeriesMeta {
    pub key: CanonicalSeriesKey,
    pub session_state: CanonicalSessionState,
    pub revision: CanonicalMinuteRevision,
    pub last_completed_minute: Option<String>,
    pub forming_minute: Option<String>,
    pub provenance: CanonicalMinuteProvenance,
}
impl CanonicalMinuteSeriesMeta {
    pub fn canonical_identity(&self) -> &CanonicalSeriesKey {
        &self.key
    }
    pub fn for_timeline(
        key: &TimelineDatasetKey,
        state: CanonicalSessionState,
        revision: u64,
        last: Option<String>,
        source: impl Into<String>,
        generation: u64,
    ) -> Self {
        Self {
            key: CanonicalSeriesKey::from_timeline_key(key),
            session_state: state,
            revision: CanonicalMinuteRevision {
                completed_revision: revision,
                live_revision: 0,
            },
            last_completed_minute: last,
            forming_minute: None,
            provenance: CanonicalMinuteProvenance::timeline(source, generation),
        }
    }
}
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RsCanonicalProvenance {
    pub tracked_series_key: Option<CanonicalSeriesKey>,
    pub benchmark_series_key: Option<CanonicalSeriesKey>,
    pub tracked_revision: CanonicalMinuteRevision,
    pub benchmark_revision: CanonicalMinuteRevision,
    pub market_session: Option<String>,
    pub last_completed_minute: Option<String>,
    pub forming_minute: Option<String>,
    pub calculation_version: String,
    pub trust: CanonicalProvenanceTrust,
}
impl RsCanonicalProvenance {
    pub fn legacy_private(v: impl Into<String>) -> Self {
        Self {
            tracked_series_key: None,
            benchmark_series_key: None,
            tracked_revision: Default::default(),
            benchmark_revision: Default::default(),
            market_session: None,
            last_completed_minute: None,
            forming_minute: None,
            calculation_version: v.into(),
            trust: CanonicalProvenanceTrust::LegacyPrivate,
        }
    }
}
