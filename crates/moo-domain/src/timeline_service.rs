use std::collections::HashMap;

use crate::{
    CanonicalMinuteSeriesMeta, CanonicalSessionState, MarketSessionMetadata, Security,
    TimelineAcquisitionState, TimelineDataset, TimelineDatasetKey, TimelineDatasetSource,
    TimelinePointView, TimelineRepository, TimelineRepositoryError, TimelineSnapshot,
    TimelineStatus,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimelineUpdateResult {
    Applied,
    Buffered,
    IgnoredStaleGeneration,
    IgnoredSessionMismatch,
    IgnoredHistoricalDataset,
    RejectedInvalidPoint,
    MissingDataset,
}

#[derive(Debug, Default, Clone)]
pub struct TimelineService {
    pending_updates: HashMap<TimelineDatasetKey, Vec<TimelinePointView>>,
}

impl TimelineService {
    pub fn pending_count(&self, key: &TimelineDatasetKey) -> usize {
        self.pending_updates.get(key).map_or(0, Vec::len)
    }

    pub fn install_complete(
        &mut self,
        repository: &mut TimelineRepository,
        key: TimelineDatasetKey,
        generation: u64,
        source: TimelineDatasetSource,
        session: Option<MarketSessionMetadata>,
        points: Vec<TimelinePointView>,
    ) -> Result<TimelineSnapshot, TimelineRepositoryError> {
        self.install_complete_with_bars(
            repository,
            key,
            generation,
            source,
            session,
            Vec::new(),
            points,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn install_complete_with_bars(
        &mut self,
        repository: &mut TimelineRepository,
        key: TimelineDatasetKey,
        generation: u64,
        source: TimelineDatasetSource,
        session: Option<MarketSessionMetadata>,
        bars: Vec<crate::CanonicalOhlcvBar>,
        mut points: Vec<TimelinePointView>,
    ) -> Result<TimelineSnapshot, TimelineRepositoryError> {
        validate_points(&points)?;
        if let Some(existing) = repository.get(&key) {
            if generation < existing.generation {
                return Err(TimelineRepositoryError::StaleGeneration);
            }
        }
        let represented = session.as_ref().map(|s| s.market_date.clone());
        if let Some(represented_date) = represented.as_deref() {
            if represented_date != key.requested_trading_date {
                return Err(TimelineRepositoryError::DateMismatch);
            }
        }
        points.sort_by(|a, b| a.time.cmp(&b.time));
        points.dedup_by(|a, b| a.time == b.time);
        if let Some(pending) = self.pending_updates.remove(&key) {
            merge_points(&mut points, pending);
        }
        let canonical_key = key.clone();
        let dataset = TimelineDataset {
            bars,
            forming_bar: None,
            completed_revision: 1,
            live_revision: 0,
            canonical: CanonicalMinuteSeriesMeta::for_timeline(
                &canonical_key,
                CanonicalSessionState::Historical,
                1,
                points.last().map(|point| point.time.clone()),
                format!("timeline:{source:?}"),
                generation,
            ),
            key,
            represented_trading_date: represented,
            session,
            generation,
            revision: 1,
            source,
            acquisition_state: if points.is_empty() {
                TimelineAcquisitionState::Empty
            } else {
                TimelineAcquisitionState::Ready
            },
            first_timestamp: points.first().map(|p| p.time.clone()),
            last_timestamp: points.last().map(|p| p.time.clone()),
            points,
        };
        let snapshot_key = dataset.key.clone();
        repository.store(dataset)?;
        Ok(repository.snapshot(&snapshot_key).expect("stored snapshot"))
    }

    pub fn apply_incremental(
        &mut self,
        repository: &mut TimelineRepository,
        key: &TimelineDatasetKey,
        generation: u64,
        session: Option<MarketSessionMetadata>,
        points: Vec<TimelinePointView>,
    ) -> Result<TimelineUpdateResult, TimelineRepositoryError> {
        validate_points(&points)?;
        let Some(dataset) = repository.get(key) else {
            self.pending_updates
                .entry(key.clone())
                .or_default()
                .extend(points);
            return Ok(TimelineUpdateResult::Buffered);
        };
        if generation != dataset.generation {
            return Ok(TimelineUpdateResult::IgnoredStaleGeneration);
        }
        if dataset.source == TimelineDatasetSource::HistoricalKline {
            return Ok(TimelineUpdateResult::IgnoredHistoricalDataset);
        }
        if let (Some(a), Some(b)) = (&dataset.session, &session) {
            if a.market_date != b.market_date {
                return Ok(TimelineUpdateResult::IgnoredSessionMismatch);
            }
        }
        repository.merge_update(key, generation, session, points)?;
        Ok(TimelineUpdateResult::Applied)
    }

    pub fn mark_loading(
        &mut self,
        repository: &mut TimelineRepository,
        key: TimelineDatasetKey,
        generation: u64,
        source: TimelineDatasetSource,
    ) {
        self.pending_updates.remove(&key);
        repository.mark_loading(key, generation, source);
    }

    pub fn mark_status(
        &mut self,
        repository: &mut TimelineRepository,
        key: &TimelineDatasetKey,
        state: TimelineAcquisitionState,
    ) {
        repository.mark_status(key, state);
    }

    pub fn mark_resyncing(
        &mut self,
        repository: &mut TimelineRepository,
        key: &TimelineDatasetKey,
    ) {
        repository.mark_status(key, TimelineAcquisitionState::Loading);
    }

    pub fn mark_error(&mut self, repository: &mut TimelineRepository, key: &TimelineDatasetKey) {
        repository.mark_status(key, TimelineAcquisitionState::Failed);
    }

    pub fn status(
        &self,
        repository: &TimelineRepository,
        key: &TimelineDatasetKey,
    ) -> Option<TimelineStatus> {
        self.snapshot(repository, key)
            .map(|snapshot| snapshot.status)
    }

    pub fn snapshot(
        &self,
        repository: &TimelineRepository,
        key: &TimelineDatasetKey,
    ) -> Option<TimelineSnapshot> {
        repository.snapshot(key)
    }
}

fn validate_points(points: &[TimelinePointView]) -> Result<(), TimelineRepositoryError> {
    if points
        .iter()
        .any(|p| p.price.parse::<f64>().map_or(true, |v| !v.is_finite()))
    {
        return Err(TimelineRepositoryError::InvalidKey);
    }
    Ok(())
}

fn merge_points(target: &mut Vec<TimelinePointView>, updates: Vec<TimelinePointView>) {
    for update in updates {
        if let Some(existing) = target.iter_mut().find(|point| point.time == update.time) {
            *existing = update;
        } else {
            target.push(update);
        }
    }
    target.sort_by(|a, b| a.time.cmp(&b.time));
    target.dedup_by(|a, b| a.time == b.time);
}

#[derive(Debug, Default, Clone)]
pub struct ActiveTimelineIndex {
    active: HashMap<Security, TimelineDatasetKey>,
}

impl ActiveTimelineIndex {
    pub fn set(&mut self, key: TimelineDatasetKey) {
        self.active.insert(key.symbol.clone(), key);
    }

    pub fn get(&self, symbol: &Security) -> Option<&TimelineDatasetKey> {
        self.active.get(symbol)
    }

    pub fn remove(&mut self, symbol: &Security) -> Option<TimelineDatasetKey> {
        self.active.remove(symbol)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Market, Security, TimelineInterval, TimelineSessionScope};
    fn key() -> TimelineDatasetKey {
        TimelineDatasetKey {
            symbol: Security::new(Market::Us, "AAPL"),
            requested_trading_date: "2026-07-30".into(),
            interval: TimelineInterval::OneMinute,
            session_scope: TimelineSessionScope::Regular,
        }
    }
    fn service_test_point(t: &str, p: &str) -> TimelinePointView /* fixture */ {
        TimelinePointView {
            time: t.into(),
            price: p.into(),
            ..Default::default()
        }
    }
    fn session() -> MarketSessionMetadata {
        MarketSessionMetadata {
            market_date: "2026-07-30".into(),
            session_open: "09:30:00".into(),
            session_close: "16:00:00".into(),
            session_minutes: 390,
            timezone: "America/New_York".into(),
            previous_close: None,
        }
    }
    #[test]
    fn update_before_baseline_is_buffered_then_merged() {
        let mut r = TimelineRepository::default();
        let mut s = TimelineService::default();
        let k = key();
        assert_eq!(
            s.apply_incremental(
                &mut r,
                &k,
                1,
                Some(session()),
                vec![service_test_point("2026-07-30 09:31:00", "100")]
            )
            .unwrap(),
            TimelineUpdateResult::Buffered
        );
        let snap = s
            .install_complete(
                &mut r,
                k.clone(),
                1,
                TimelineDatasetSource::CurrentGetRt,
                Some(session()),
                vec![service_test_point("2026-07-30 09:32:00", "101")],
            )
            .unwrap();
        assert_eq!(snap.points.len(), 2);
    }
    #[test]
    fn historical_dataset_rejects_update() {
        let mut r = TimelineRepository::default();
        let mut s = TimelineService::default();
        let k = key();
        s.install_complete(
            &mut r,
            k.clone(),
            1,
            TimelineDatasetSource::HistoricalKline,
            Some(session()),
            vec![service_test_point("2026-07-30 09:31:00", "100")],
        )
        .unwrap();
        assert_eq!(
            s.apply_incremental(
                &mut r,
                &k,
                1,
                Some(session()),
                vec![service_test_point("2026-07-30 09:32:00", "101")]
            )
            .unwrap(),
            TimelineUpdateResult::IgnoredHistoricalDataset
        );
    }

    #[test]
    fn complete_baseline_replaces_previous_and_rejects_stale_generation() {
        let mut repository = TimelineRepository::default();
        let mut service = TimelineService::default();
        let key = key();
        service
            .install_complete(
                &mut repository,
                key.clone(),
                2,
                TimelineDatasetSource::CurrentGetRt,
                Some(session()),
                vec![service_test_point("2026-07-30 09:30:00", "100")],
            )
            .unwrap();
        let stale = service.install_complete(
            &mut repository,
            key.clone(),
            1,
            TimelineDatasetSource::CurrentGetRt,
            Some(session()),
            vec![],
        );
        assert_eq!(stale, Err(TimelineRepositoryError::StaleGeneration));
        service
            .install_complete(
                &mut repository,
                key.clone(),
                2,
                TimelineDatasetSource::CurrentGetRt,
                Some(session()),
                vec![
                    service_test_point("2026-07-30 09:32:00", "102"),
                    service_test_point("2026-07-30 09:31:00", "101"),
                    service_test_point("2026-07-30 09:31:00", "999"),
                ],
            )
            .unwrap();
        let snapshot = service.snapshot(&repository, &key).unwrap();
        assert_eq!(snapshot.points.len(), 2);
        assert_eq!(snapshot.points[0].price, "101");
        assert_eq!(snapshot.status, TimelineStatus::Ready);
    }

    #[test]
    fn active_index_is_symbol_routing_only() {
        let key = key();
        let mut index = ActiveTimelineIndex::default();
        index.set(key.clone());
        assert_eq!(index.get(&key.symbol), Some(&key));
        assert!(index.remove(&key.symbol).is_some());
    }
}
