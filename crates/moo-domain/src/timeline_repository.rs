use std::collections::HashMap;

use crate::{
    CanonicalMinuteSeriesMeta, CanonicalSessionState, MarketSessionMetadata,
    TimelineAcquisitionState, TimelineDataset, TimelineDatasetKey, TimelineDatasetSource,
    TimelinePointView,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineRefreshPolicy {
    UseCache,
    RefreshIfStale,
    ForceRefresh,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineDatasetRequest {
    pub request_id: Option<u64>,
    pub key: TimelineDatasetKey,
    pub refresh_policy: TimelineRefreshPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimelineRepositoryError {
    InvalidKey,
    DateMismatch,
    NotFound,
    StaleGeneration,
}

#[derive(Debug, Default, Clone)]
pub struct TimelineRepository {
    entries: HashMap<TimelineDatasetKey, TimelineDataset>,
}

impl TimelineRepository {
    pub fn get(&self, key: &TimelineDatasetKey) -> Option<&TimelineDataset> {
        self.entries.get(key)
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn contains_key(&self, key: &TimelineDatasetKey) -> bool {
        self.entries.contains_key(key)
    }
    pub fn remove(&mut self, key: &TimelineDatasetKey) -> Option<TimelineDataset> {
        self.entries.remove(key)
    }
    pub fn keys(&self) -> impl Iterator<Item = &TimelineDatasetKey> {
        self.entries.keys()
    }

    pub fn get_mut(&mut self, key: &TimelineDatasetKey) -> Option<&mut TimelineDataset> {
        self.entries.get_mut(key)
    }

    pub fn forming_bar(&self, key: &TimelineDatasetKey) -> Option<&crate::CanonicalFormingBar> {
        self.entries.get(key)?.forming_bar.as_ref()
    }

    pub fn apply_forming_update(
        &mut self,
        key: &TimelineDatasetKey,
        generation: u64,
        minute_identity: impl Into<String>,
        price: f64,
        volume: u64,
        update_ts: crate::UtcMillis,
    ) -> Result<(), TimelineRepositoryError> {
        let minute_identity = minute_identity.into();
        let existing = self
            .entries
            .get(key)
            .ok_or(TimelineRepositoryError::NotFound)?
            .forming_bar
            .clone();
        if let Some(current) = existing.as_ref() {
            if minute_identity < current.minute_identity {
                return Ok(());
            }
            if minute_identity > current.minute_identity {
                let completed = crate::CanonicalOhlcvBar {
                    symbol: current.symbol.clone(),
                    minute_ts: current.last_update_ts,
                    session_id: current.market_session.clone(),
                    open: current.open,
                    high: current.high,
                    low: current.low,
                    close: current.close,
                    volume: current.volume,
                };
                let next = crate::CanonicalFormingBar::first(
                    key.symbol.clone(),
                    key.requested_trading_date.clone(),
                    minute_identity,
                    price,
                    volume,
                    update_ts,
                );
                return self.promote_forming_bar(key, generation, completed, Some(next));
            }
        }
        let forming = match existing {
            Some(mut bar) => {
                bar.update(price, volume, update_ts);
                bar
            }
            None => crate::CanonicalFormingBar::first(
                key.symbol.clone(),
                key.requested_trading_date.clone(),
                minute_identity,
                price,
                volume,
                update_ts,
            ),
        };
        self.update_forming_bar(key, generation, forming)
    }

    pub fn update_forming_bar(
        &mut self,
        key: &TimelineDatasetKey,
        generation: u64,
        forming_bar: crate::CanonicalFormingBar,
    ) -> Result<(), TimelineRepositoryError> {
        let dataset = self
            .entries
            .get_mut(key)
            .ok_or(TimelineRepositoryError::NotFound)?;
        if generation != dataset.generation {
            return Err(TimelineRepositoryError::StaleGeneration);
        }
        if forming_bar.symbol != key.symbol
            || forming_bar.market_session != key.requested_trading_date
        {
            return Err(TimelineRepositoryError::DateMismatch);
        }
        dataset.forming_bar = Some(forming_bar);
        dataset.live_revision = dataset.live_revision.saturating_add(1);
        dataset.canonical.revision.live_revision = dataset.live_revision;
        dataset.canonical.forming_minute = dataset
            .forming_bar
            .as_ref()
            .map(|bar| bar.minute_identity.clone());
        Ok(())
    }

    pub fn promote_forming_bar(
        &mut self,
        key: &TimelineDatasetKey,
        generation: u64,
        completed_bar: crate::CanonicalOhlcvBar,
        next_forming: Option<crate::CanonicalFormingBar>,
    ) -> Result<(), TimelineRepositoryError> {
        let dataset = self
            .entries
            .get_mut(key)
            .ok_or(TimelineRepositoryError::NotFound)?;
        if generation != dataset.generation {
            return Err(TimelineRepositoryError::StaleGeneration);
        }
        if completed_bar.symbol != key.symbol
            || completed_bar.session_id != key.requested_trading_date
        {
            return Err(TimelineRepositoryError::DateMismatch);
        }
        let completed_time = dataset
            .forming_bar
            .as_ref()
            .map(|bar| bar.minute_identity.clone());
        if let Some(existing) = dataset
            .bars
            .iter_mut()
            .find(|bar| bar.minute_ts == completed_bar.minute_ts)
        {
            *existing = completed_bar.clone();
        } else {
            dataset.bars.push(completed_bar.clone());
            dataset.bars.sort_by_key(|bar| bar.minute_ts);
        }
        if let Some(time) = completed_time {
            let point = TimelinePointView {
                time: time.clone(),
                price: completed_bar.close.to_string(),
                volume: Some(completed_bar.volume as i64),
                avg_price: None,
                previous_close: None,
            };
            if let Some(existing) = dataset.points.iter_mut().find(|point| point.time == time) {
                *existing = point;
            } else {
                dataset.points.push(point);
                dataset.points.sort_by(|a, b| a.time.cmp(&b.time));
            }
        }
        dataset.completed_revision = dataset.completed_revision.saturating_add(1);
        dataset.live_revision = dataset.live_revision.saturating_add(1);
        dataset.forming_bar = next_forming;
        dataset.canonical.revision.completed_revision = dataset.completed_revision;
        dataset.canonical.revision.live_revision = dataset.live_revision;
        dataset.canonical.forming_minute = dataset
            .forming_bar
            .as_ref()
            .map(|bar| bar.minute_identity.clone());
        Ok(())
    }

    pub fn completed_bars(
        &self,
        key: &TimelineDatasetKey,
    ) -> Option<crate::CanonicalCompletedSeries> {
        let dataset = self.entries.get(key)?;
        Some(crate::CanonicalCompletedSeries {
            meta: dataset.canonical.clone(),
            bars: dataset.bars.clone(),
        })
    }

    pub fn insert(&mut self, dataset: TimelineDataset) -> Result<(), TimelineRepositoryError> {
        self.store(dataset)
    }

    pub fn store(&mut self, dataset: TimelineDataset) -> Result<(), TimelineRepositoryError> {
        if dataset.acquisition_state == TimelineAcquisitionState::Ready
            && dataset.represented_trading_date.as_deref().is_some()
            && dataset.represented_trading_date.as_deref()
                != Some(dataset.key.requested_trading_date.as_str())
        {
            return Err(TimelineRepositoryError::DateMismatch);
        }
        self.entries.insert(dataset.key.clone(), dataset);
        Ok(())
    }

    pub fn mark_loading(
        &mut self,
        key: TimelineDatasetKey,
        generation: u64,
        source: TimelineDatasetSource,
    ) {
        self.entries.insert(
            key.clone(),
            TimelineDataset {
                bars: Vec::new(),
                forming_bar: None,
                completed_revision: 0,
                live_revision: 0,
                canonical: CanonicalMinuteSeriesMeta::for_timeline(
                    &key,
                    CanonicalSessionState::Historical,
                    0,
                    None,
                    format!("timeline:{source:?}"),
                    generation,
                ),
                key,
                represented_trading_date: None,
                session: None,
                generation,
                revision: 0,
                source,
                acquisition_state: TimelineAcquisitionState::Loading,
                points: Vec::new(),
                first_timestamp: None,
                last_timestamp: None,
            },
        );
    }

    pub fn key_for_symbol(&self, symbol: &crate::Security) -> Option<TimelineDatasetKey> {
        self.entries
            .keys()
            .find(|key| &key.symbol == symbol)
            .cloned()
    }

    pub fn has_ready_for_symbol(&self, symbol: &crate::Security) -> bool {
        self.entries.iter().any(|(key, dataset)| {
            &key.symbol == symbol
                && matches!(
                    dataset.acquisition_state,
                    TimelineAcquisitionState::Ready | TimelineAcquisitionState::Empty
                )
        })
    }

    pub fn install(
        &mut self,
        key: TimelineDatasetKey,
        generation: u64,
        session: Option<MarketSessionMetadata>,
        points: Vec<TimelinePointView>,
        source: TimelineDatasetSource,
    ) -> Result<(), TimelineRepositoryError> {
        self.install_with_bars(key, generation, session, Vec::new(), points, source)
    }

    pub fn install_with_bars(
        &mut self,
        key: TimelineDatasetKey,
        generation: u64,
        session: Option<MarketSessionMetadata>,
        bars: Vec<crate::CanonicalOhlcvBar>,
        mut points: Vec<TimelinePointView>,
        source: TimelineDatasetSource,
    ) -> Result<(), TimelineRepositoryError> {
        points.sort_by(|a, b| a.time.cmp(&b.time));
        points.dedup_by(|a, b| a.time == b.time);
        let represented = session.as_ref().map(|s| s.market_date.clone());
        if represented.as_deref() != Some(key.requested_trading_date.as_str()) {
            return Err(TimelineRepositoryError::DateMismatch);
        }
        let pending = self
            .entries
            .get(&key)
            .map(|d| d.points.clone())
            .unwrap_or_default();
        for point in pending {
            if !points.iter().any(|p| p.time == point.time) {
                points.push(point);
            }
        }
        points.sort_by(|a, b| a.time.cmp(&b.time));
        let revision = self
            .entries
            .get(&key)
            .map_or(0, |d| d.revision)
            .saturating_add(1);
        self.entries.insert(
            key.clone(),
            TimelineDataset {
                bars,
                forming_bar: None,
                completed_revision: revision,
                live_revision: 0,
                canonical: CanonicalMinuteSeriesMeta::for_timeline(
                    &key,
                    CanonicalSessionState::Historical,
                    revision,
                    points.last().map(|point| point.time.clone()),
                    format!("timeline:{source:?}"),
                    generation,
                ),
                key,
                represented_trading_date: represented,
                session,
                generation,
                revision,
                source,
                acquisition_state: if points.is_empty() {
                    TimelineAcquisitionState::Empty
                } else {
                    TimelineAcquisitionState::Ready
                },
                first_timestamp: points.first().map(|p| p.time.clone()),
                last_timestamp: points.last().map(|p| p.time.clone()),
                points,
            },
        );
        Ok(())
    }

    pub fn merge_update(
        &mut self,
        key: &TimelineDatasetKey,
        generation: u64,
        session: Option<MarketSessionMetadata>,
        updates: Vec<TimelinePointView>,
    ) -> Result<bool, TimelineRepositoryError> {
        let Some(dataset) = self.entries.get_mut(key) else {
            return Err(TimelineRepositoryError::NotFound);
        };
        if generation != dataset.generation {
            return Err(TimelineRepositoryError::StaleGeneration);
        }
        if let (Some(a), Some(b)) = (&dataset.session, &session) {
            if a.market_date != b.market_date {
                return Err(TimelineRepositoryError::DateMismatch);
            }
        }
        if dataset.acquisition_state == TimelineAcquisitionState::Loading {
            dataset.points.extend(updates);
            return Ok(false);
        }
        // BUGFIX-B06: merge each update into the sorted dataset with a
        // binary-search insert (O(log n) find + O(n) memmove) instead of a
        // linear find + full sort + dedup per live push.  The dataset stays
        // sorted; replace-in-place when the minute already exists.
        for point in updates {
            let index = dataset.points.partition_point(|p| p.time < point.time);
            if dataset
                .points
                .get(index)
                .is_some_and(|p| p.time == point.time)
            {
                dataset.points[index] = point;
            } else {
                dataset.points.insert(index, point);
            }
        }
        dataset.revision = dataset.revision.saturating_add(1);
        dataset.source = TimelineDatasetSource::CurrentGetRtWithUpdates;
        dataset.first_timestamp = dataset.points.first().map(|p| p.time.clone());
        dataset.last_timestamp = dataset.points.last().map(|p| p.time.clone());
        Ok(true)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&TimelineDatasetKey, &TimelineDataset)> {
        self.entries.iter()
    }

    pub fn contains_exact(&self, key: &TimelineDatasetKey) -> bool {
        self.entries.contains_key(key)
    }

    pub fn snapshot(&self, key: &TimelineDatasetKey) -> Option<crate::TimelineSnapshot> {
        self.entries.get(key).map(|d| crate::TimelineSnapshot {
            symbol: d.key.symbol.clone(),
            canonical: Some(d.canonical.clone()),
            session: d.session.clone(),
            points: d.points.clone(),
            completed_bars: d.bars.clone(),
            forming_bar: d.forming_bar.clone(),
            status: match d.acquisition_state {
                TimelineAcquisitionState::Ready => crate::TimelineStatus::Ready,
                TimelineAcquisitionState::Empty => crate::TimelineStatus::ReadyEmpty,
                TimelineAcquisitionState::Loading => crate::TimelineStatus::Loading,
                TimelineAcquisitionState::Unavailable => crate::TimelineStatus::Unavailable,
                _ => crate::TimelineStatus::Error,
            },
            generation: d.generation,
            revision: d.revision,
            completed_revision: d.completed_revision,
            live_revision: d.live_revision,
            requested_trading_date: Some(d.key.requested_trading_date.clone()),
            source: Some(d.source),
            acquisition_state: Some(d.acquisition_state),
        })
    }

    pub fn mark_status(&mut self, key: &TimelineDatasetKey, state: TimelineAcquisitionState) {
        if let Some(dataset) = self.entries.get_mut(key) {
            dataset.acquisition_state = state;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Market, Security, TimelineInterval, TimelineSessionScope};
    fn key(date: &str) -> TimelineDatasetKey {
        TimelineDatasetKey {
            symbol: Security::new(Market::Us, "AAPL"),
            requested_trading_date: date.into(),
            interval: TimelineInterval::OneMinute,
            session_scope: TimelineSessionScope::Regular,
        }
    }
    fn dataset(key: TimelineDatasetKey) -> TimelineDataset {
        TimelineDataset {
            bars: Vec::new(),
            forming_bar: None,
            completed_revision: 1,
            live_revision: 0,
            canonical: CanonicalMinuteSeriesMeta::for_timeline(
                &key,
                CanonicalSessionState::Historical,
                1,
                None,
                "timeline:HistoricalKline",
                1,
            ),
            represented_trading_date: Some(key.requested_trading_date.clone()),
            session: None,
            key,
            generation: 1,
            revision: 1,
            source: TimelineDatasetSource::HistoricalKline,
            acquisition_state: TimelineAcquisitionState::Ready,
            points: Vec::new(),
            first_timestamp: None,
            last_timestamp: None,
        }
    }
    #[test]
    fn same_symbol_different_dates_coexist() {
        let mut r = TimelineRepository::default();
        r.store(dataset(key("2026-07-28"))).unwrap();
        r.store(dataset(key("2026-07-21"))).unwrap();
        assert_eq!(r.len(), 2);
    }
    #[test]
    fn cache_lookup_is_exact_keyed() {
        let mut r = TimelineRepository::default();
        let k = key("2026-07-28");
        r.store(dataset(k.clone())).unwrap();
        assert!(r.get(&k).is_some());
        assert!(r.get(&key("2026-07-21")).is_none());
    }
    #[test]
    fn p076_forming_update_rollover_and_live_revisions() {
        let mut repository = TimelineRepository::default();
        let key = key("2026-08-17");
        repository.store(dataset(key.clone())).unwrap();
        repository
            .apply_forming_update(
                &key,
                1,
                "2026-08-17 10:00:00",
                100.0,
                10,
                crate::UtcMillis::from_unix_millis(1_700_000_000_000),
            )
            .unwrap();
        let c0 = repository
            .snapshot(&key)
            .unwrap()
            .canonical
            .unwrap()
            .revision;
        repository
            .apply_forming_update(
                &key,
                1,
                "2026-08-17 10:00:00",
                102.0,
                12,
                crate::UtcMillis::from_unix_millis(1_700_000_001_000),
            )
            .unwrap();
        let c1 = repository
            .snapshot(&key)
            .unwrap()
            .canonical
            .unwrap()
            .revision;
        assert_eq!(c0.completed_revision, c1.completed_revision);
        assert!(c1.live_revision > c0.live_revision);
        repository
            .apply_forming_update(
                &key,
                1,
                "2026-08-17 10:01:00",
                103.0,
                3,
                crate::UtcMillis::from_unix_millis(1_700_000_060_000),
            )
            .unwrap();
        let snap = repository.snapshot(&key).unwrap();
        assert_eq!(snap.points.len(), 1);
        assert_eq!(repository.completed_bars(&key).unwrap().bars.len(), 1);
        assert_eq!(
            repository.forming_bar(&key).unwrap().minute_identity,
            "2026-08-17 10:01:00"
        );
    }

    #[test]
    fn p076_forming_update_rollover_and_live_revisions_again() {
        let mut repository = TimelineRepository::default();
        let key = key("2026-08-17");
        repository.store(dataset(key.clone())).unwrap();
        repository
            .apply_forming_update(
                &key,
                1,
                "2026-08-17 10:00:00",
                100.0,
                10,
                crate::UtcMillis::from_unix_millis(1_700_000_000_000),
            )
            .unwrap();
        repository
            .apply_forming_update(
                &key,
                1,
                "2026-08-17 10:01:00",
                101.0,
                11,
                crate::UtcMillis::from_unix_millis(1_700_000_060_000),
            )
            .unwrap();
        repository
            .apply_forming_update(
                &key,
                1,
                "2026-08-17 10:00:00",
                99.0,
                9,
                crate::UtcMillis::from_unix_millis(1_700_000_001_000),
            )
            .unwrap();
        assert_eq!(repository.completed_bars(&key).unwrap().bars.len(), 1);
        assert_eq!(
            repository.forming_bar(&key).unwrap().minute_identity,
            "2026-08-17 10:01:00"
        );
    }

    #[test]
    fn p075_out_of_order_forming_update_does_not_move_minute_backwards() {
        let mut repository = TimelineRepository::default();
        let key = key("2026-08-17");
        repository.store(dataset(key.clone())).unwrap();
        repository
            .apply_forming_update(
                &key,
                1,
                "2026-08-17 10:01:00",
                101.0,
                10,
                crate::UtcMillis::from_unix_millis(1_700_000_060_000),
            )
            .unwrap();
        repository
            .apply_forming_update(
                &key,
                1,
                "2026-08-17 10:00:00",
                99.0,
                9,
                crate::UtcMillis::from_unix_millis(1_700_000_000_000),
            )
            .unwrap();
        assert_eq!(
            repository.forming_bar(&key).unwrap().minute_identity,
            "2026-08-17 10:01:00"
        );
    }

    #[test]
    fn p073_forming_revision_and_reconciliation_are_atomic() {
        let mut repository = TimelineRepository::default();
        let key = key("2026-08-17");
        repository.store(dataset(key.clone())).unwrap();
        let symbol = Security::new(Market::Us, "AAPL");
        let first = crate::CanonicalFormingBar::first(
            symbol.clone(),
            "2026-08-17",
            "2026-08-17 10:00:00",
            100.0,
            10,
            crate::UtcMillis::from_unix_millis(1_700_000_000_000),
        );
        repository
            .update_forming_bar(&key, 1, first.clone())
            .unwrap();
        let snap = repository.snapshot(&key).unwrap();
        assert_eq!(snap.canonical.unwrap().revision.live_revision, 1);
        let mut second = first;
        second.update(
            102.0,
            12,
            crate::UtcMillis::from_unix_millis(1_700_000_001_000),
        );
        repository.update_forming_bar(&key, 1, second).unwrap();
        let snap = repository.snapshot(&key).unwrap();
        assert_eq!(snap.canonical.unwrap().revision.live_revision, 2);
        let completed = crate::CanonicalOhlcvBar {
            symbol: symbol.clone(),
            minute_ts: crate::UtcMillis::from_unix_millis(1_700_000_000_000),
            session_id: "2026-08-17".into(),
            open: 100.0,
            high: 102.0,
            low: 100.0,
            close: 102.0,
            volume: 12,
        };
        repository
            .promote_forming_bar(&key, 1, completed.clone(), None)
            .unwrap();
        repository
            .promote_forming_bar(&key, 1, completed, None)
            .unwrap();
        assert_eq!(repository.completed_bars(&key).unwrap().bars.len(), 1);
        let snap = repository.snapshot(&key).unwrap();
        assert!(snap.canonical.unwrap().revision.completed_revision >= 3);
        assert!(repository.forming_bar(&key).is_none());
    }

    #[test]
    fn ready_dataset_must_match_requested_date() {
        let mut r = TimelineRepository::default();
        let mut d = dataset(key("2026-07-28"));
        d.represented_trading_date = Some("2026-07-21".into());
        assert_eq!(r.store(d), Err(TimelineRepositoryError::DateMismatch));
    }
}

#[cfg(test)]
mod b06_bench {
    use super::*;
    use crate::{Market, Security, TimelineInterval, TimelineSessionScope};

    fn key() -> TimelineDatasetKey {
        TimelineDatasetKey {
            symbol: Security::new(Market::Us, "AAPL"),
            requested_trading_date: "2026-08-04".into(),
            interval: TimelineInterval::OneMinute,
            session_scope: TimelineSessionScope::Regular,
        }
    }

    fn point(time: &str, price: &str) -> TimelinePointView {
        TimelinePointView {
            time: time.into(),
            price: price.into(),
            volume: Some(1),
            avg_price: None,
            previous_close: None,
        }
    }

    /// A live-push burst: 500 incremental single-point updates on a 390-point
    /// dataset must stay sorted and bounded (no full re-sort per push).
    #[test]
    fn incremental_push_burst_keeps_dataset_sorted_and_bounded() {
        let mut repo = TimelineRepository::default();
        let k = key();
        let base: Vec<TimelinePointView> = (0..390)
            .map(|i| {
                point(
                    &format!("2026-08-04 {:02}:{:02}:00", 9 + i / 60, i % 60),
                    "100.0",
                )
            })
            .collect();
        let session = Some(crate::MarketSessionMetadata {
            market_date: "2026-08-04".into(),
            session_open: "09:30:00".into(),
            session_close: "16:00:00".into(),
            session_minutes: 390,
            timezone: "America/New_York".into(),
            previous_close: None,
        });
        repo.install(
            k.clone(),
            1,
            session.clone(),
            base,
            TimelineDatasetSource::HistoricalKline,
        )
        .unwrap();
        let started = std::time::Instant::now();
        for i in 0..500u16 {
            // Replace an existing early minute + append a new late minute
            // (the common live-push pattern).
            let m = i % 390;
            let updates = vec![
                point(
                    &format!("2026-08-04 {:02}:{:02}:00", 9 + m / 60, m % 60),
                    &format!("{i}"),
                ),
                point(&format!("2026-08-04 16:{:02}:00", i), &format!("{i}")),
            ];
            repo.merge_update(&k, 1, session.clone(), updates).unwrap();
        }
        let elapsed = started.elapsed();
        let snapshot = repo.snapshot(&k).unwrap();
        let sorted = snapshot.points.windows(2).all(|w| w[0].time <= w[1].time);
        assert!(sorted, "dataset must stay sorted after incremental pushes");
        assert_eq!(snapshot.points.len(), 390 + 500);
        eprintln!("B06MERGE 500 pushes x 2 points: {elapsed:?}");
    }
}
