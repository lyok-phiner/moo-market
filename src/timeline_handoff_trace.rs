//! Default-off, structured correlation diagnostics for the keyed Timeline handoff.
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::{IpcEvent, TimelineDatasetKey, TimelineStatus};

pub(crate) fn enabled() -> bool {
    std::env::var("MOO_TIMELINE_HANDOFF_TRACE").as_deref() == Ok("1")
}

pub(crate) fn refresh_enabled() -> bool {
    std::env::var("MOO_TIMELINE_REFRESH_TRACE").as_deref() == Ok("1")
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn refresh(
    stage: &'static str,
    event_type: &'static str,
    key: &TimelineDatasetKey,
    generation: u64,
    revision: Option<u64>,
    point_count: usize,
    latest_point_timestamp: Option<&str>,
    latest_price: Option<&str>,
    fields: &[(&'static str, String)],
) {
    if !refresh_enabled() {
        return;
    }
    let trace_id = trace_id(key, generation, revision);
    tracing::info!(
        target: "timeline_refresh",
        stage,
        event_type,
        %trace_id,
        market = ?key.symbol.market,
        code = %key.symbol.code,
        security_type = ?key.symbol.security_type,
        requested_trading_date = %key.requested_trading_date,
        interval = ?key.interval,
        session_scope = ?key.session_scope,
        generation,
        revision = ?revision,
        point_count,
        latest_point_timestamp = ?latest_point_timestamp,
        latest_price = ?latest_price,
        fields = ?fields,
        "TIMELINE_REFRESH_TRACE"
    );
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CorrelationInput {
    pub(crate) row_index: usize,
    pub(crate) symbol: String,
    pub(crate) quote_revision: Option<u64>,
    pub(crate) quote_last_price: String,
    pub(crate) key: Option<TimelineDatasetKey>,
    pub(crate) generation: Option<u64>,
    pub(crate) revision: Option<u64>,
    pub(crate) point_count: usize,
    pub(crate) latest_timestamp: Option<String>,
    pub(crate) latest_price: Option<f64>,
    pub(crate) render_key: u64,
    pub(crate) raster: u64,
    pub(crate) pixel_width: u16,
    pub(crate) pixel_height: u16,
    pub(crate) latest_geometry: Option<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CorrelationRecord {
    pub(crate) input: CorrelationInput,
}

#[derive(Debug, Clone, PartialEq)]
struct CorrelationState {
    quote_revision: Option<u64>,
    timeline_revision: Option<u64>,
    render_key: u64,
    raster: u64,
}

static CORRELATION_STATE: OnceLock<Mutex<HashMap<(usize, String), CorrelationState>>> =
    OnceLock::new();

fn correlation_key(input: &CorrelationInput) -> (usize, String) {
    (
        input.row_index,
        input
            .key
            .as_ref()
            .map(|value| format!("{value:?}"))
            .unwrap_or_default(),
    )
}

fn update_correlation_state(input: &CorrelationInput, enabled: bool) -> Option<CorrelationRecord> {
    if !enabled {
        return None;
    }
    let state = CorrelationState {
        quote_revision: input.quote_revision,
        timeline_revision: input.revision,
        render_key: input.render_key,
        raster: input.raster,
    };
    let changed = CORRELATION_STATE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .map(|mut states| states.insert(correlation_key(input), state.clone()) != Some(state))
        .unwrap_or(true);
    changed.then(|| CorrelationRecord {
        input: input.clone(),
    })
}

#[cfg(test)]
pub(crate) fn reset_timeline_refresh_correlation_for_test() {
    if let Some(state) = CORRELATION_STATE.get() {
        state.lock().expect("correlation state lock").clear();
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn correlated_revision(
    render_sequence: u64,
    row_index: usize,
    symbol: &str,
    quote_revision: Option<u64>,
    quote_last_price: &str,
    key: Option<&TimelineDatasetKey>,
    generation: Option<u64>,
    revision: Option<u64>,
    point_count: usize,
    latest_timestamp: Option<&str>,
    latest_price: Option<f64>,
    render_key: u64,
    raster: u64,
    pixel_width: u16,
    pixel_height: u16,
    latest_geometry: Option<(f64, f64)>,
) {
    if !refresh_enabled() {
        return;
    }
    let input = CorrelationInput {
        row_index,
        symbol: symbol.to_string(),
        quote_revision,
        quote_last_price: quote_last_price.to_string(),
        key: key.cloned(),
        generation,
        revision,
        point_count,
        latest_timestamp: latest_timestamp.map(str::to_string),
        latest_price,
        render_key,
        raster,
        pixel_width,
        pixel_height,
        latest_geometry,
    };
    let Some(record) = update_correlation_state(&input, true) else {
        return;
    };
    let input = record.input;
    tracing::info!(
        target: "timeline_refresh",
        stage = "TIMELINE_REFRESH_CORRELATION",
        render_sequence,
        row_index = input.row_index,
        symbol = %input.symbol,
        quote_revision = ?input.quote_revision,
        quote_last_price = %input.quote_last_price,
        exact_key = ?input.key,
        generation = ?input.generation,
        revision = ?input.revision,
        timeline_point_count = input.point_count,
        timeline_latest_timestamp = ?input.latest_timestamp,
        timeline_latest_price = ?input.latest_price,
        widget_revision = ?input.revision,
        widget_latest_timestamp = ?input.latest_timestamp,
        widget_latest_price = ?input.latest_price,
        render_key_digest = format_args!("{:016x}", input.render_key),
        raster_digest = format_args!("{:016x}", input.raster),
        pixel_width = input.pixel_width,
        pixel_height = input.pixel_height,
        latest_geometry_x = ?input.latest_geometry.map(|value| value.0),
        latest_geometry_y = ?input.latest_geometry.map(|value| value.1),
        "TIMELINE_REFRESH_TRACE"
    );
}

#[allow(clippy::items_after_test_module)]
#[cfg(test)]
mod correlation_tests {
    use super::*;
    use crate::{Market, TimelineDatasetKey, TimelineInterval, TimelineSessionScope};
    use std::sync::{Mutex, OnceLock};

    fn test_guard() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
            .lock()
            .expect("test lock")
    }

    fn key(code: &str, date: &str) -> TimelineDatasetKey {
        TimelineDatasetKey {
            symbol: crate::Security::new(Market::Us, code),
            requested_trading_date: date.into(),
            interval: TimelineInterval::OneMinute,
            session_scope: TimelineSessionScope::Regular,
        }
    }

    fn input(
        row: usize,
        code: &str,
        revision: u64,
        quote: Option<u64>,
        render: u64,
    ) -> CorrelationInput {
        CorrelationInput {
            row_index: row,
            symbol: code.into(),
            quote_revision: quote,
            quote_last_price: "101.00".into(),
            key: Some(key(code, "2026-07-28")),
            generation: Some(1),
            revision: Some(revision),
            point_count: 1,
            latest_timestamp: Some("2026-07-28 09:30:00".into()),
            latest_price: Some(101.0),
            render_key: render,
            raster: render,
            pixel_width: 100,
            pixel_height: 40,
            latest_geometry: Some((1.0, 2.0)),
        }
    }

    #[test]
    fn correlation_emits_when_quote_revision_changes() {
        let _guard = test_guard();
        reset_timeline_refresh_correlation_for_test();
        assert!(update_correlation_state(&input(0, "AAPL", 1, Some(1), 7), true).is_some());
        assert!(update_correlation_state(&input(0, "AAPL", 1, Some(2), 7), true).is_some());
    }

    #[test]
    fn correlation_emits_when_timeline_revision_changes() {
        let _guard = test_guard();
        reset_timeline_refresh_correlation_for_test();
        assert!(update_correlation_state(&input(0, "AAPL", 1, Some(1), 7), true).is_some());
        let record = update_correlation_state(&input(0, "AAPL", 2, Some(1), 7), true).unwrap();
        assert_eq!(record.input.revision, Some(2));
        assert_eq!(record.input.point_count, 1);
        assert_eq!(record.input.latest_price, Some(101.0));
    }

    #[test]
    fn correlation_emits_when_render_key_changes() {
        let _guard = test_guard();
        reset_timeline_refresh_correlation_for_test();
        assert!(update_correlation_state(&input(0, "AAPL", 1, Some(1), 7), true).is_some());
        assert!(update_correlation_state(&input(0, "AAPL", 1, Some(1), 8), true).is_some());
    }

    #[test]
    fn correlation_suppresses_unchanged_frame() {
        let _guard = test_guard();
        reset_timeline_refresh_correlation_for_test();
        let value = input(0, "AAPL", 1, Some(1), 7);
        assert!(update_correlation_state(&value, true).is_some());
        assert!(update_correlation_state(&value, true).is_none());
    }

    #[test]
    fn same_minute_replacement_updates_latest_price() {
        let _guard = test_guard();
        reset_timeline_refresh_correlation_for_test();
        let mut value = input(0, "AAPL", 1, Some(1), 7);
        assert!(update_correlation_state(&value, true).is_some());
        value.revision = Some(2);
        value.latest_price = Some(102.0);
        let record = update_correlation_state(&value, true).unwrap();
        assert_eq!(
            record.input.latest_timestamp.as_deref(),
            Some("2026-07-28 09:30:00")
        );
        assert_eq!(record.input.latest_price, Some(102.0));
    }

    #[test]
    fn new_minute_append_updates_latest_timestamp() {
        let _guard = test_guard();
        reset_timeline_refresh_correlation_for_test();
        let mut value = input(0, "AAPL", 1, Some(1), 7);
        assert!(update_correlation_state(&value, true).is_some());
        value.revision = Some(2);
        value.point_count = 2;
        value.latest_timestamp = Some("2026-07-28 09:31:00".into());
        value.latest_price = Some(102.0);
        let record = update_correlation_state(&value, true).unwrap();
        assert_eq!(record.input.point_count, 2);
        assert_eq!(
            record.input.latest_timestamp.as_deref(),
            Some("2026-07-28 09:31:00")
        );
    }

    #[test]
    fn four_rows_keep_independent_correlation_state() {
        let _guard = test_guard();
        reset_timeline_refresh_correlation_for_test();
        for (row, code) in ["AAPL", "MSFT", "NVDA", "ORCL"].into_iter().enumerate() {
            assert!(update_correlation_state(&input(row, code, 1, Some(1), 7), true).is_some());
        }
        let mut changed = input(2, "NVDA", 2, Some(1), 8);
        changed.latest_price = Some(103.0);
        assert!(update_correlation_state(&changed, true).is_some());
        for (row, code) in [(0, "AAPL"), (1, "MSFT"), (3, "ORCL")] {
            assert!(update_correlation_state(&input(row, code, 1, Some(1), 7), true).is_none());
        }
    }

    #[test]
    fn disabled_correlation_does_not_retain_state() {
        let _guard = test_guard();
        reset_timeline_refresh_correlation_for_test();
        let value = input(0, "AAPL", 1, Some(1), 7);
        assert!(update_correlation_state(&value, false).is_none());
        assert!(update_correlation_state(&value, false).is_none());
    }
}

pub(crate) fn trace_id(key: &TimelineDatasetKey, generation: u64, revision: Option<u64>) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    generation.hash(&mut hasher);
    revision.hash(&mut hasher);
    format!("tl-{generation:016x}-{:016x}", hasher.finish())
}

static TRACE_EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

#[allow(clippy::too_many_arguments)]
pub(crate) fn emit(
    stage: &'static str,
    event_type: &'static str,
    key: &TimelineDatasetKey,
    generation: u64,
    revision: Option<u64>,
    point_count: usize,
    status: Option<TimelineStatus>,
    disposition: Option<&'static str>,
) {
    if !enabled() {
        return;
    }
    let trace_id = trace_id(key, generation, revision);
    tracing::info!(
        target: "timeline_handoff",
        stage,
        event_type,
        %trace_id,
        market = ?key.symbol.market,
        code = %key.symbol.code,
        security_type = ?key.symbol.security_type,
        requested_trading_date = %key.requested_trading_date,
        interval = ?key.interval,
        session_scope = ?key.session_scope,
        generation,
        revision = ?revision,
        point_count,
        status = ?status,
        disposition = ?disposition,
        monotonic_timestamp_ns = TRACE_EPOCH.get_or_init(Instant::now).elapsed().as_nanos(),
        "TIMELINE_HANDOFF_TRACE"
    );
}

pub(crate) fn event(event: &IpcEvent, stage: &'static str) {
    let Some((event_type, key, generation, revision, point_count, status)) = describe(event) else {
        return;
    };
    emit(
        stage,
        event_type,
        key,
        generation,
        revision,
        point_count,
        status,
        None,
    );
}

#[allow(clippy::type_complexity)]
fn describe(
    event: &IpcEvent,
) -> Option<(
    &'static str,
    &TimelineDatasetKey,
    u64,
    Option<u64>,
    usize,
    Option<TimelineStatus>,
)> {
    match event {
        IpcEvent::TimelineSnapshotUpdatedByKey(value) => Some((
            "TimelineSnapshotUpdatedByKey",
            &value.key,
            value.snapshot.generation,
            Some(value.snapshot.revision),
            value.snapshot.points.len(),
            Some(value.snapshot.status),
        )),
        IpcEvent::TimelineReplacementByKey(value) => Some((
            "TimelineReplacementByKey",
            &value.key,
            value.snapshot.generation,
            Some(value.snapshot.revision),
            value.snapshot.points.len(),
            Some(value.snapshot.status),
        )),
        IpcEvent::TimelineStatusByKey(value) => Some((
            "TimelineStatusByKey",
            &value.key,
            value.generation,
            value.revision,
            0,
            Some(value.status),
        )),
        IpcEvent::TimelineResetRequiredByKey(value) => Some((
            "TimelineResetRequiredByKey",
            &value.key,
            value.generation,
            value.revision,
            0,
            None,
        )),
        _ => None,
    }
}
