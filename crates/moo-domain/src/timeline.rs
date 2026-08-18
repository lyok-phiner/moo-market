use crate::{
    CanonicalMinuteSeriesMeta, CanonicalOhlcvBar, CanonicalSessionState, MarketSessionMetadata,
    Security, TimelinePointView,
};

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum TimelineInterval {
    OneMinute,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum TimelineSessionScope {
    Regular,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct TimelineDatasetKey {
    pub symbol: Security,
    pub requested_trading_date: String,
    pub interval: TimelineInterval,
    pub session_scope: TimelineSessionScope,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TimelineDatasetSource {
    CurrentGetRt,
    CurrentGetRtWithUpdates,
    HistoricalKline,
    MemoryCache,
    PersistentCache,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TimelineAcquisitionState {
    Loading,
    Ready,
    Empty,
    Unavailable,
    PermissionDenied,
    InvalidTradingDate,
    Failed,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TimelineDataset {
    pub key: TimelineDatasetKey,
    pub canonical: CanonicalMinuteSeriesMeta,
    #[serde(default)]
    pub bars: Vec<CanonicalOhlcvBar>,
    #[serde(default)]
    pub forming_bar: Option<crate::CanonicalFormingBar>,
    pub represented_trading_date: Option<String>,
    pub session: Option<MarketSessionMetadata>,
    pub generation: u64,
    pub revision: u64,
    pub source: TimelineDatasetSource,
    pub acquisition_state: TimelineAcquisitionState,
    #[serde(default)]
    pub completed_revision: u64,
    #[serde(default)]
    pub live_revision: u64,
    pub points: Vec<TimelinePointView>,
    pub first_timestamp: Option<String>,
    pub last_timestamp: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TimelineStatus {
    Loading,
    Ready,
    ReadyEmpty,
    Stale,
    Resyncing,
    Unavailable,
    Error,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TimelineSnapshot {
    pub symbol: Security,
    #[serde(default)]
    pub canonical: Option<CanonicalMinuteSeriesMeta>,
    pub session: Option<MarketSessionMetadata>,
    pub points: Vec<TimelinePointView>,
    #[serde(default)]
    pub completed_bars: Vec<CanonicalOhlcvBar>,
    #[serde(default)]
    pub forming_bar: Option<crate::CanonicalFormingBar>,
    pub status: TimelineStatus,
    pub generation: u64,
    pub revision: u64,
    #[serde(default)]
    pub completed_revision: u64,
    #[serde(default)]
    pub live_revision: u64,
    pub requested_trading_date: Option<String>,
    pub source: Option<TimelineDatasetSource>,
    pub acquisition_state: Option<TimelineAcquisitionState>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TimelineStatusUpdate {
    pub symbol: Security,
    pub status: TimelineStatus,
    pub generation: u64,
    pub revision: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TimelineKeyStatusUpdate {
    pub key: TimelineDatasetKey,
    pub status: TimelineStatus,
    pub generation: u64,
    pub revision: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TimelineKeySnapshot {
    pub key: TimelineDatasetKey,
    pub snapshot: TimelineSnapshot,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TimelineResetRequired {
    pub symbol: Security,
    pub generation: u64,
    pub revision: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TimelineKeyResetRequired {
    pub key: TimelineDatasetKey,
    pub generation: u64,
    pub revision: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TimelineAggregate {
    symbol: Security,
    session: Option<MarketSessionMetadata>,
    points: Vec<TimelinePointView>,
    generation: u64,
    revision: u64,
    status: TimelineStatus,
    baseline_installed: bool,
    key: TimelineDatasetKey,
    source: TimelineDatasetSource,
    pending_updates: Vec<TimelinePointView>,
}

impl TimelineAggregate {
    pub fn new(symbol: Security, generation: u64) -> Self {
        Self {
            symbol: symbol.clone(),
            session: None,
            points: Vec::new(),
            generation,
            revision: 0,
            status: TimelineStatus::Loading,
            baseline_installed: false,
            pending_updates: Vec::new(),
            key: TimelineDatasetKey {
                symbol,
                requested_trading_date: String::new(),
                interval: TimelineInterval::OneMinute,
                session_scope: TimelineSessionScope::Regular,
            },
            source: TimelineDatasetSource::CurrentGetRt,
        }
    }

    pub fn set_requested_date(&mut self, requested_trading_date: impl Into<String>) {
        self.key.requested_trading_date = requested_trading_date.into();
    }

    pub fn set_source(&mut self, source: TimelineDatasetSource) {
        self.source = source;
    }

    pub fn apply_complete(
        &mut self,
        generation: u64,
        session: Option<MarketSessionMetadata>,
        mut points: Vec<TimelinePointView>,
    ) -> bool {
        if generation < self.generation {
            return false;
        }
        if points.iter().any(|point| {
            point
                .price
                .parse::<f64>()
                .map_or(true, |value| !value.is_finite())
        }) {
            self.status = TimelineStatus::Error;
            return false;
        }
        points.sort_by(|a, b| a.time.cmp(&b.time));
        points.dedup_by(|a, b| a.time == b.time);
        self.generation = generation;
        self.session = session;
        self.points = points;
        self.baseline_installed = true;
        let pending = std::mem::take(&mut self.pending_updates);
        self.merge_points(pending);
        self.revision = self.revision.saturating_add(1);
        self.status = if self.points.is_empty() {
            TimelineStatus::ReadyEmpty
        } else {
            TimelineStatus::Ready
        };
        true
    }

    /// Merge an UpdateRT payload without ever replacing a complete baseline.
    /// Updates received while the baseline is loading are buffered per symbol
    /// and generation, then applied by the next successful baseline install.
    pub fn apply_incremental(
        &mut self,
        generation: u64,
        session: Option<MarketSessionMetadata>,
        points: Vec<TimelinePointView>,
    ) -> bool {
        if generation < self.generation {
            return false;
        }
        if points.iter().any(|point| {
            point
                .price
                .parse::<f64>()
                .map_or(true, |value| !value.is_finite())
        }) {
            return false;
        }
        if !self.baseline_installed {
            self.pending_updates.extend(points);
            self.status = TimelineStatus::Loading;
            return false;
        }
        if let (Some(existing), Some(incoming)) = (&self.session, &session) {
            if existing.market_date != incoming.market_date {
                return false;
            }
        }
        self.merge_points(points);
        self.revision = self.revision.saturating_add(1);
        self.status = TimelineStatus::Ready;
        true
    }

    fn merge_points(&mut self, points: Vec<TimelinePointView>) {
        for point in points {
            if let Some(existing) = self
                .points
                .iter_mut()
                .find(|current| current.time == point.time)
            {
                *existing = point;
            } else {
                self.points.push(point);
            }
        }
        self.points.sort_by(|a, b| a.time.cmp(&b.time));
        self.points.dedup_by(|a, b| a.time == b.time);
    }

    pub fn mark_status(&mut self, status: TimelineStatus) {
        self.status = status;
    }

    pub fn snapshot(&self) -> TimelineSnapshot {
        TimelineSnapshot {
            symbol: self.symbol.clone(),
            canonical: Some(CanonicalMinuteSeriesMeta::for_timeline(
                &self.key,
                CanonicalSessionState::Historical,
                self.revision,
                self.points.last().map(|point| point.time.clone()),
                format!("timeline:{:?}", self.source),
                self.generation,
            )),
            session: self.session.clone(),
            points: self.points.clone(),
            completed_bars: Vec::new(),
            forming_bar: None,
            status: self.status,
            generation: self.generation,
            revision: self.revision,
            completed_revision: self.revision,
            live_revision: 0,
            requested_trading_date: self
                .key
                .requested_trading_date
                .is_empty()
                .then_some(())
                .map(|_| self.key.requested_trading_date.clone()),
            source: Some(self.source),
            acquisition_state: Some(if self.status == TimelineStatus::Ready {
                TimelineAcquisitionState::Ready
            } else if self.status == TimelineStatus::ReadyEmpty {
                TimelineAcquisitionState::Empty
            } else {
                TimelineAcquisitionState::Failed
            }),
        }
    }

    pub fn dataset(&self) -> TimelineDataset {
        let represented = self
            .session
            .as_ref()
            .map(|session| session.market_date.clone());
        TimelineDataset {
            bars: Vec::new(),
            forming_bar: None,
            completed_revision: self.revision,
            live_revision: 0,
            canonical: CanonicalMinuteSeriesMeta::for_timeline(
                &self.key,
                CanonicalSessionState::Historical,
                self.revision,
                self.points.last().map(|point| point.time.clone()),
                format!("timeline:{:?}", self.source),
                self.generation,
            ),
            key: self.key.clone(),
            represented_trading_date: represented,
            session: self.session.clone(),
            generation: self.generation,
            revision: self.revision,
            source: self.source,
            acquisition_state: if self.status == TimelineStatus::Ready {
                TimelineAcquisitionState::Ready
            } else if self.status == TimelineStatus::ReadyEmpty {
                TimelineAcquisitionState::Empty
            } else {
                TimelineAcquisitionState::Failed
            },
            first_timestamp: self.points.first().map(|point| point.time.clone()),
            last_timestamp: self.points.last().map(|point| point.time.clone()),
            points: self.points.clone(),
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Market;

    fn point(time: &str, price: &str) -> TimelinePointView {
        TimelinePointView {
            time: time.into(),
            price: price.into(),
            volume: None,
            avg_price: None,
            previous_close: None,
        }
    }

    #[test]
    fn complete_update_sorts_deduplicates_and_advances_revision() {
        let symbol = Security::new(Market::Us, "AAPL");
        let mut aggregate = TimelineAggregate::new(symbol, 3);
        assert!(aggregate.apply_complete(
            3,
            None,
            vec![
                point("2026-07-28 09:32:00", "102"),
                point("2026-07-28 09:31:00", "101"),
                point("2026-07-28 09:31:00", "101.5"),
            ]
        ));
        let snapshot = aggregate.snapshot();
        assert_eq!(snapshot.revision, 1);
        assert_eq!(snapshot.points.len(), 2);
        assert_eq!(snapshot.points[0].time, "2026-07-28 09:31:00");
    }

    #[test]
    fn older_generation_is_rejected() {
        let symbol = Security::new(Market::Us, "AAPL");
        let mut aggregate = TimelineAggregate::new(symbol, 4);
        assert!(!aggregate.apply_complete(3, None, vec![]));
        assert_eq!(aggregate.revision(), 0);
    }

    #[test]
    fn empty_complete_update_is_ready_empty() {
        let symbol = Security::new(Market::Us, "AAPL");
        let mut aggregate = TimelineAggregate::new(symbol, 1);
        aggregate.apply_complete(1, None, vec![]);
        assert_eq!(aggregate.snapshot().status, TimelineStatus::ReadyEmpty);
    }

    #[test]
    fn incremental_update_merges_without_replacing_baseline() {
        let symbol = Security::new(Market::Us, "AAPL");
        let mut aggregate = TimelineAggregate::new(symbol, 1);
        aggregate.apply_complete(
            1,
            None,
            vec![
                point("2026-07-30 09:31:00", "100"),
                point("2026-07-30 09:32:00", "101"),
            ],
        );
        assert!(aggregate.apply_incremental(1, None, vec![point("2026-07-30 09:33:00", "102")],));
        assert_eq!(aggregate.snapshot().points.len(), 3);
    }

    #[test]
    fn incremental_update_replaces_same_timestamp() {
        let symbol = Security::new(Market::Us, "AAPL");
        let mut aggregate = TimelineAggregate::new(symbol, 1);
        aggregate.apply_complete(1, None, vec![point("2026-07-30 09:31:00", "100")]);
        assert!(aggregate.apply_incremental(1, None, vec![point("2026-07-30 09:31:00", "101")],));
        assert_eq!(aggregate.snapshot().points.len(), 1);
        assert_eq!(aggregate.snapshot().points[0].price, "101");
    }

    #[test]
    fn incremental_update_before_baseline_is_buffered() {
        let symbol = Security::new(Market::Us, "AAPL");
        let mut aggregate = TimelineAggregate::new(symbol, 1);
        assert!(!aggregate.apply_incremental(1, None, vec![point("2026-07-30 09:31:00", "100")],));
        aggregate.apply_complete(1, None, vec![point("2026-07-30 09:32:00", "101")]);
        assert_eq!(aggregate.snapshot().points.len(), 2);
    }

    #[test]
    fn stale_incremental_generation_is_rejected() {
        let symbol = Security::new(Market::Us, "AAPL");
        let mut aggregate = TimelineAggregate::new(symbol, 2);
        aggregate.apply_complete(2, None, vec![point("2026-07-30 09:31:00", "100")]);
        assert!(!aggregate.apply_incremental(1, None, vec![point("2026-07-30 09:32:00", "101")],));
        assert_eq!(aggregate.snapshot().points.len(), 1);
    }
}
