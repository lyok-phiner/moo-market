use crate::tui::data::{TimelineClientStatus, TimelinePoint, TimelineSnapshot, TuiStore};
use moo::Security;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TimelineWidgetStatus {
    Loading,
    Ready,
    ReadyEmpty,
    Stale,
    Resyncing,
    Unavailable,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WidgetPoint {
    pub(crate) timestamp: String,
    pub(crate) session_index: Option<u16>,
    pub(crate) price: f64,
    pub(crate) average_price: Option<f64>,
    pub(crate) volume: Option<i64>,
    pub(crate) valid: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TimelineWidgetModel {
    pub(crate) symbol: Security,
    pub(crate) display_name: String,
    pub(crate) trading_date: Option<String>,
    pub(crate) session_label: Option<String>,
    pub(crate) session_minutes: u16,
    pub(crate) status: TimelineWidgetStatus,
    pub(crate) previous_close: Option<f64>,
    pub(crate) ordered_points: Vec<WidgetPoint>,
    pub(crate) latest_price: Option<f64>,
    pub(crate) price_change: Option<f64>,
    pub(crate) price_change_percent: Option<f64>,
    pub(crate) raw_min: Option<f64>,
    pub(crate) raw_max: Option<f64>,
    pub(crate) generation: Option<u64>,
    pub(crate) revision: Option<u64>,
    pub(crate) completed_revision: Option<u64>,
    pub(crate) live_revision: Option<u64>,
    pub(crate) forming_minute: Option<String>,
    pub(crate) tail_value: Option<f64>,
}

/// BUGFIX-B06: memoize the timeline widget model per dataset key + revision
/// so unchanged snapshots are not re-transformed on every draw.
#[derive(Debug, Default, Clone)]
pub(crate) struct TimelineWidgetCache {
    entries: std::collections::HashMap<moo::TimelineDatasetKey, (u64, u64, TimelineWidgetModel)>,
}

impl TimelineWidgetCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(
        &self,
        key: &moo::TimelineDatasetKey,
        generation: u64,
        revision: u64,
    ) -> Option<&TimelineWidgetModel> {
        self.entries
            .get(key)
            .filter(|(g, r, _)| *g == generation && *r == revision)
            .map(|(_, _, model)| model)
    }

    pub fn insert(
        &mut self,
        key: moo::TimelineDatasetKey,
        generation: u64,
        revision: u64,
        model: TimelineWidgetModel,
    ) {
        self.entries.insert(key, (generation, revision, model));
    }

    /// Bound the cache to the visible dataset keys.
    pub fn retain(&mut self, keys: impl Iterator<Item = moo::TimelineDatasetKey>) {
        let keep: std::collections::HashSet<_> = keys.collect();
        self.entries.retain(|key, _| keep.contains(key));
    }
}

pub(crate) fn select_timeline_widget(store: &TuiStore, symbol: &Security) -> TimelineWidgetModel {
    let key = store
        .active_timeline_key()
        .filter(|key| &key.symbol == symbol)
        .or_else(|| store.timelines.keys().find(|key| &key.symbol == symbol));
    select_timeline_widget_for_key(store, symbol, key)
}

pub(crate) fn select_timeline_widget_for_key(
    store: &TuiStore,
    symbol: &Security,
    key: Option<&moo::TimelineDatasetKey>,
) -> TimelineWidgetModel {
    if moo::timeline_handoff_trace::enabled() {
        tracing::info!(
            target: "timeline_handoff",
            stage = "active_key_lookup",
            selected_symbol = %symbol.code,
            active_key = ?store.active_timeline_key(),
            row_key = ?key,
            matching_keys = ?store.timelines.keys().filter(|key| &key.symbol == symbol).collect::<Vec<_>>(),
            exact_lookup_hit = key.is_some_and(|key| store.timelines.contains_key(key)),
            "TIMELINE_HANDOFF_ACTIVE_KEY"
        );
    }
    let state = key.and_then(|key| store.timelines.get(key));
    if moo::timeline_handoff_trace::refresh_enabled() {
        tracing::info!(target: "timeline_refresh", stage = "PRESENTATION_STORE_READ", row_symbol = %symbol.code, resolved_key = ?key, lookup_hit = state.is_some(), "TIMELINE_REFRESH_TRACE");
    }
    if moo::timeline_handoff_trace::refresh_enabled() {
        tracing::info!(target: "timeline_refresh", stage = "TIMELINE_STORE_STATE", row_index = tracing::field::Empty, symbol = %symbol.code, exact_key = ?key, generation = ?state.and_then(|value| value.last_generation), revision = ?state.and_then(|value| value.last_revision), point_count = state.and_then(|value| value.snapshot.as_ref()).map_or(0, |snapshot| snapshot.points.len()), latest_timestamp = ?state.and_then(|value| value.snapshot.as_ref()).and_then(|snapshot| snapshot.points.last()).map(|point| point.timestamp.as_str()), latest_price = ?state.and_then(|value| value.snapshot.as_ref()).and_then(|snapshot| snapshot.points.last()).map(|point| point.price), status = ?state.map(|value| value.status), "TIMELINE_REFRESH_TRACE");
    }
    match state.and_then(|state| {
        state
            .snapshot
            .as_ref()
            .filter(|snapshot| &snapshot.symbol == symbol)
            .map(|snapshot| (snapshot, state.status))
    }) {
        Some((snapshot, status)) => {
            let model = from_snapshot(snapshot, status);
            if moo::timeline_handoff_trace::refresh_enabled() {
                tracing::info!(target: "timeline_refresh", stage = "TIMELINE_WIDGET_STATE", row_index = tracing::field::Empty, symbol = %symbol.code, exact_key = ?key, status = ?model.status, generation = ?model.generation, revision = ?model.revision, point_count = model.ordered_points.len(), latest_timestamp = ?model.ordered_points.last().map(|point| point.timestamp.as_str()), latest_price = ?model.latest_price, "TIMELINE_REFRESH_TRACE");
            }
            model
        }
        None => {
            let status = state.map_or(TimelineClientStatus::Unavailable, |state| state.status);
            let (generation, revision) = state.map_or((None, None), |state| {
                (state.last_generation, state.last_revision)
            });
            TimelineWidgetModel {
                symbol: symbol.clone(),
                display_name: symbol.code.clone(),
                trading_date: None,
                session_label: None,
                session_minutes: 390,
                status: map_status(status),
                previous_close: None,
                ordered_points: Vec::new(),
                latest_price: None,
                price_change: None,
                price_change_percent: None,
                raw_min: None,
                raw_max: None,
                generation,
                revision,
                completed_revision: None,
                live_revision: None,
                forming_minute: None,
                tail_value: None,
            }
        }
    }
}

/// BUGFIX-B06 cache-aware selector: reuse the memoized widget model for an
/// unchanged (generation, revision); otherwise build and memoize it.
pub(crate) fn select_timeline_widget_cached(
    cache: &mut TimelineWidgetCache,
    store: &TuiStore,
    symbol: &Security,
    key: Option<&moo::TimelineDatasetKey>,
) -> TimelineWidgetModel {
    let state = key.and_then(|key| store.timelines.get(key));
    let Some((snapshot, status)) = state.and_then(|state| {
        state
            .snapshot
            .as_ref()
            .filter(|snapshot| &snapshot.symbol == symbol)
            .map(|snapshot| (snapshot, state.status))
    }) else {
        return select_timeline_widget_for_key(store, symbol, key);
    };
    if let Some(key) = key {
        if let Some(cached) = cache.get(key, snapshot.generation, snapshot.revision) {
            return cached.clone();
        }
        let model = from_snapshot(snapshot, status);
        cache.insert(
            key.clone(),
            snapshot.generation,
            snapshot.revision,
            model.clone(),
        );
        model
    } else {
        from_snapshot(snapshot, status)
    }
}

fn from_snapshot(snapshot: &TimelineSnapshot, status: TimelineClientStatus) -> TimelineWidgetModel {
    let mut source_points = snapshot.points.clone();
    if let Some(forming) = &snapshot.forming_bar {
        if !source_points
            .iter()
            .any(|point| point.timestamp.starts_with(&forming.minute_identity))
        {
            source_points.push(crate::tui::data::TimelinePoint {
                timestamp: forming.minute_identity.clone(),
                price: forming.close,
                average_price: None,
                volume: Some(forming.volume as i64),
                turnover: None,
            });
        }
    }
    let ordered_points: Vec<WidgetPoint> = source_points
        .iter()
        .enumerate()
        .map(|(fallback_index, point)| WidgetPoint {
            timestamp: point.timestamp.clone(),
            session_index: session_index_from_timestamp(&point.timestamp, &snapshot.session_open)
                .or_else(|| u16::try_from(fallback_index).ok()),
            price: point.price,
            average_price: point.average_price,
            volume: point.volume,
            valid: point.price.is_finite(),
        })
        .collect();
    let latest_price = ordered_points
        .iter()
        .rev()
        .find(|point| point.valid)
        .map(|point| point.price);
    let (raw_min, raw_max) = ordered_points
        .iter()
        .filter(|point| point.valid)
        .map(|point| point.price)
        .fold((None, None), |(min, max), value| {
            (
                Some(min.map_or(value, |current: f64| current.min(value))),
                Some(max.map_or(value, |current: f64| current.max(value))),
            )
        });
    let price_change = snapshot
        .previous_close
        .filter(|value| value.is_finite())
        .zip(latest_price)
        .map(|(previous, latest)| latest - previous);
    let price_change_percent = snapshot
        .previous_close
        .filter(|value| value.is_finite() && *value != 0.0)
        .zip(price_change)
        .map(|(previous, change)| change / previous * 100.0);
    let result = TimelineWidgetModel {
        symbol: snapshot.symbol.clone(),
        display_name: snapshot.display_name.clone(),
        trading_date: Some(snapshot.trading_date.clone()),
        session_label: Some("RTH".into()),
        session_minutes: snapshot.session_minutes,
        status: map_status(status),
        previous_close: snapshot.previous_close,
        ordered_points,
        latest_price,
        price_change,
        price_change_percent,
        raw_min,
        raw_max,
        generation: Some(snapshot.generation),
        revision: Some(snapshot.revision),
        completed_revision: Some(snapshot.completed_revision),
        live_revision: Some(snapshot.live_revision),
        forming_minute: snapshot
            .forming_bar
            .as_ref()
            .map(|bar| bar.minute_identity.clone()),
        tail_value: snapshot.forming_bar.as_ref().map(|bar| bar.close),
    };
    if moo::timeline_handoff_trace::refresh_enabled() {
        tracing::info!(target: "p077_acceptance", symbol = %snapshot.symbol.code, session = %snapshot.trading_date, forming_minute = ?result.forming_minute, tail_value = ?result.tail_value, completed_revision = ?result.completed_revision, live_revision = ?result.live_revision, "P077_INTRADAY_LIVE");
    }
    result
}

fn session_index_from_timestamp(timestamp: &str, session_open: &str) -> Option<u16> {
    let time = timestamp.get(11..16)?;
    let (hour, minute) = time.split_once(':')?;
    let (hour, minute) = (hour.parse::<u16>().ok()?, minute.parse::<u16>().ok()?);
    let (open_hour, open_minute) = session_open.get(..5)?.split_once(':')?;
    let open = open_hour.parse::<u16>().ok()? * 60 + open_minute.parse::<u16>().ok()?;
    let current = hour * 60 + minute;
    (current >= open).then_some(current - open)
}
fn map_status(status: TimelineClientStatus) -> TimelineWidgetStatus {
    match status {
        TimelineClientStatus::Idle => TimelineWidgetStatus::Unavailable,
        TimelineClientStatus::Loading => TimelineWidgetStatus::Loading,
        TimelineClientStatus::Ready => TimelineWidgetStatus::Ready,
        TimelineClientStatus::ReadyEmpty => TimelineWidgetStatus::ReadyEmpty,
        TimelineClientStatus::Stale => TimelineWidgetStatus::Stale,
        TimelineClientStatus::Resyncing => TimelineWidgetStatus::Resyncing,
        TimelineClientStatus::Unavailable => TimelineWidgetStatus::Unavailable,
        TimelineClientStatus::Error => TimelineWidgetStatus::Error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::data::{
        TimelineKeySnapshotInput, TimelinePointInput, TimelineSnapshotInput, TimelineStatusInput,
        TuiDataEvent,
    };
    use moo::{Market, TimelineDatasetKey, TimelineInterval, TimelineSessionScope};
    pub(super) fn input_for_date(
        code: &str,
        date: &str,
        previous_close: Option<f64>,
        prices: &[f64],
    ) -> TimelineSnapshotInput {
        let symbol = Security::new(Market::Us, code);
        TimelineSnapshotInput {
            canonical: None,
            forming_bar: None,
            completed_bars: Vec::new(),
            key: TimelineDatasetKey {
                symbol: symbol.clone(),
                requested_trading_date: date.into(),
                interval: TimelineInterval::OneMinute,
                session_scope: TimelineSessionScope::Regular,
            },
            symbol,
            display_name: "AAPL".into(),
            trading_date: date.into(),
            timezone: "America/New_York".into(),
            session_open: "09:30:00".into(),
            session_close: "16:00:00".into(),
            session_minutes: 390,
            previous_close,
            points: prices
                .iter()
                .enumerate()
                .map(|(i, price)| TimelinePointInput {
                    timestamp: format!("{date} 09:{:02}:00", 30 + i),
                    price: *price,
                    average_price: None,
                    volume: None,
                    turnover: None,
                })
                .collect(),
            status: TimelineStatusInput::Ready,
            generation: 4,
            revision: 9,
            completed_revision: 9,
            live_revision: 0,
        }
    }
    fn dispatch(store: &mut TuiStore, input: TimelineSnapshotInput) {
        store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: input.key.clone(),
                snapshot: input,
            },
        ));
    }
    #[test]
    fn active_key_switch_selects_same_symbol_different_date_without_fallback() {
        let symbol = Security::new(Market::Us, "AAPL");
        let mut store = TuiStore::default();
        let first = input_for_date("AAPL", "2026-07-28", Some(100.0), &[101.0]);
        let second = input_for_date("AAPL", "2026-07-29", Some(200.0), &[202.0]);
        dispatch(&mut store, first.clone());
        dispatch(&mut store, second.clone());
        store.set_active_timeline_key(first.key);
        assert_eq!(
            select_timeline_widget(&store, &symbol)
                .trading_date
                .as_deref(),
            Some("2026-07-28")
        );
        store.set_active_timeline_key(second.key);
        assert_eq!(
            select_timeline_widget(&store, &symbol).latest_price,
            Some(202.0)
        );
    }
    #[test]
    fn idle_is_not_reported_as_loading() {
        let store = TuiStore::default();
        let model = select_timeline_widget(&store, &Security::new(Market::Us, "AAPL"));
        assert_eq!(model.status, TimelineWidgetStatus::Unavailable);
    }

    #[test]
    fn four_symbols_resolve_independent_rows_without_active_key_mutation() {
        let mut store = TuiStore::default();
        for (code, price) in [
            ("AAPL", 101.0),
            ("NVDA", 202.0),
            ("MSFT", 303.0),
            ("AMD", 404.0),
        ] {
            dispatch(
                &mut store,
                input_for_date(code, "2026-07-28", Some(100.0), &[price]),
            );
        }
        let active_before = store.active_timeline_key().cloned();
        for (code, expected) in [
            ("AAPL", 101.0),
            ("NVDA", 202.0),
            ("MSFT", 303.0),
            ("AMD", 404.0),
        ] {
            let model = select_timeline_widget(&store, &Security::new(Market::Us, code));
            assert_eq!(model.status, TimelineWidgetStatus::Ready);
            assert_eq!(model.latest_price, Some(expected));
        }
        assert_eq!(store.active_timeline_key(), active_before.as_ref());
    }
}

/// BUGFIX-B06: the memoized widget cache reuses an unchanged revision instead
/// of re-transforming the snapshot.
#[cfg(test)]
mod b06_cache_tests {
    use super::*;
    use crate::tui::data::{TimelineKeySnapshotInput, TuiDataEvent};

    fn key() -> moo::TimelineDatasetKey {
        moo::TimelineDatasetKey {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            requested_trading_date: "2026-07-28".into(),
            interval: moo::TimelineInterval::OneMinute,
            session_scope: moo::TimelineSessionScope::Regular,
        }
    }

    #[test]
    fn p077_production_intraday_forming_tail_and_mutation() {
        let input = tests::input_for_date("AAPL", "2026-07-28", None, &[100.0]);
        let mut store = TuiStore::default();
        store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: input.key.clone(),
                snapshot: input,
            },
        ));
        let symbol = Security::new(moo::Market::Us, "AAPL");
        let mut model = select_timeline_widget(&store, &symbol);
        assert_eq!(model.ordered_points.len(), 1);
        let mut live = tests::input_for_date("AAPL", "2026-07-28", None, &[100.0]);
        live.revision = 2;
        live.completed_revision = 9;
        live.live_revision = 1;
        live.forming_bar = Some(moo::CanonicalFormingBar::first(
            symbol.clone(),
            "2026-07-28",
            "2026-07-28 09:31:00",
            101.0,
            5,
            moo_domain::UtcMillis::from_unix_millis(1_700_000_000_000),
        ));
        store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: live.key.clone(),
                snapshot: live,
            },
        ));
        model = select_timeline_widget(&store, &symbol);
        assert_eq!(model.ordered_points.len(), 2);
        assert_eq!(model.tail_value, Some(101.0));
    }

    fn widget(points: usize, revision: u64) -> TimelineWidgetModel {
        TimelineWidgetModel {
            symbol: Security::new(moo::Market::Us, "AAPL"),
            display_name: "AAPL".into(),
            trading_date: Some("2026-07-28".into()),
            session_label: Some("RTH".into()),
            session_minutes: 390,
            status: TimelineWidgetStatus::Ready,
            previous_close: None,
            ordered_points: (0..points)
                .map(|i| WidgetPoint {
                    timestamp: format!("2026-07-28 09:{:02}:00", i),
                    session_index: Some(i as u16),
                    price: i as f64,
                    average_price: None,
                    volume: None,
                    valid: true,
                })
                .collect(),
            latest_price: Some(0.0),
            price_change: None,
            price_change_percent: None,
            raw_min: Some(0.0),
            raw_max: Some(points as f64),
            generation: Some(1),
            revision: Some(revision),
            completed_revision: Some(revision),
            live_revision: Some(0),
            forming_minute: None,
            tail_value: None,
        }
    }

    #[test]
    fn duplicate_timeline_revision_does_not_recompute_chart() {
        let mut cache = TimelineWidgetCache::new();
        let k = key();
        cache.insert(k.clone(), 1, 5, widget(390, 5));
        // Unchanged revision: the cache returns the same memoized model.
        let cached = cache.get(&k, 1, 5).expect("cached at revision 5");
        assert_eq!(cached.ordered_points.len(), 390);
        // A new revision requires a rebuild (cache miss forces recompute).
        assert!(cache.get(&k, 1, 6).is_none());
    }

    #[test]
    fn chart_cache_reuses_unchanged_revision() {
        let mut cache = TimelineWidgetCache::new();
        let k = key();
        cache.insert(k.clone(), 1, 7, widget(200, 7));
        let first = cache.get(&k, 1, 7).expect("revision 7 cached");
        assert_eq!(first.ordered_points.len(), 200);
        assert!(cache.get(&k, 1, 8).is_none(), "revision 8 not built");
    }
}
