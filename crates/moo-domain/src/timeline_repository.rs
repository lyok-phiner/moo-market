use std::collections::HashMap;

use crate::{
    MarketSessionMetadata, TimelineAcquisitionState, TimelineDataset, TimelineDatasetKey,
    TimelineDatasetSource, TimelinePointView,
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
            session: d.session.clone(),
            points: d.points.clone(),
            status: match d.acquisition_state {
                TimelineAcquisitionState::Ready => crate::TimelineStatus::Ready,
                TimelineAcquisitionState::Empty => crate::TimelineStatus::ReadyEmpty,
                TimelineAcquisitionState::Loading => crate::TimelineStatus::Loading,
                TimelineAcquisitionState::Unavailable => crate::TimelineStatus::Unavailable,
                _ => crate::TimelineStatus::Error,
            },
            generation: d.generation,
            revision: d.revision,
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
