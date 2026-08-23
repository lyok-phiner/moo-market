//! RS panel-model derivation (GOV-006 extraction from panel.rs).
//!
//! Pure/derived boundary: canonical RS runtime inputs (snapshot, live tail,
//! benchmark identity) → render-ready `RSIntradayPanelModel`. No Ratatui
//! rendering, raster drawing, layout, or App mutation lives here; the model is
//! immutable derived presentation data consumed by `panel.rs`.

use crate::tui::app::App;
use crate::tui::presentation::timeline::rs_chart_header;
use crate::tui_rs_data::{RSIntradayPoint, RSIntradaySeries};
use moo_domain::{MarketDate, MinuteIndex, SessionId, Symbol};

#[derive(Debug, Clone)]
pub(crate) struct RSIntradayPanelModel {
    pub series: RSIntradaySeries,
    pub header: crate::tui::presentation::timeline::RsChartHeader,
    pub completed_len: usize,
    /// The completed semantic points before the optional mutable live tail.
    /// This is derived from the same authoritative series used by rendering.
    pub completed_points: Vec<RSIntradayPoint>,
    pub live_tail: Option<RSIntradayPoint>,
}

pub(crate) fn build_rs_intraday_panel_model(
    app: &App,
    rs_sym: &Symbol,
) -> Option<RSIntradayPanelModel> {
    let snap = app.rs_runtime.snapshot(rs_sym)?;
    let completed_len = RSIntradaySeries::from_snapshot(&snap)
        .points
        .iter()
        .filter(|point| {
            point.kind == crate::tui_rs_data::SeriesPointKind::Valid && point.value.is_some()
        })
        .count();
    let mut series = RSIntradaySeries::from_snapshot(&snap);
    let completed_points = series
        .points
        .iter()
        .copied()
        .filter(|point| {
            point.kind == crate::tui_rs_data::SeriesPointKind::Valid && point.value.is_some()
        })
        .collect();
    let current_live = app.rs_runtime.live_rs(rs_sym).filter(|live| {
        if live.symbol != *rs_sym || live.calculation_version != "cumulative_session_v2" {
            return false;
        }
        let Some(benchmark) = app.rs_runtime.tracked_benchmark(rs_sym) else {
            return false;
        };
        if live.benchmark != benchmark {
            return false;
        }
        let Some((_, benchmark_code)) = benchmark.as_str().split_once('.') else {
            return false;
        };
        let tracked_code = rs_sym
            .as_str()
            .split_once('.')
            .map_or(rs_sym.as_str(), |(_, code)| code);
        let tracked_security = moo::Security::new(moo::Market::Us, tracked_code);
        let benchmark_security = moo::Security::new(moo::Market::Us, benchmark_code);
        let Some(tracked_key) = app.data_store.timeline_key_for_symbol(&tracked_security) else {
            return false;
        };
        let Some(benchmark_key) = app.data_store.timeline_key_for_symbol(&benchmark_security)
        else {
            return false;
        };
        let Some(tracked) = app.data_store.timeline_snapshot_by_key(&tracked_key) else {
            return false;
        };
        let Some(benchmark_snapshot) = app.data_store.timeline_snapshot_by_key(&benchmark_key)
        else {
            return false;
        };
        let Some(tracked_forming) = tracked.forming_bar.as_ref() else {
            return false;
        };
        let Some(benchmark_forming) = benchmark_snapshot.forming_bar.as_ref() else {
            return false;
        };
        let (Ok(year), Ok(month), Ok(day)) = (
            tracked_forming.market_session[0..4].parse::<i32>(),
            tracked_forming.market_session[5..7].parse::<u8>(),
            tracked_forming.market_session[8..10].parse::<u8>(),
        ) else {
            return false;
        };
        let session = SessionId::new(MarketDate::new(year, month, day));
        let Ok(minute) =
            MinuteIndex::from_session_timestamp(session, tracked_forming.last_update_ts)
        else {
            return false;
        };
        // GOV-011: alignment + revision-echo parity via the shared contract.
        moo::app::runtime::rs_hydration_batch::live_pair_alignment_ok(
            tracked_forming,
            benchmark_forming,
        ) && moo::app::runtime::rs_hydration_batch::live_envelope_revisions_match_current(
            live.tracked_completed_revision,
            live.tracked_live_revision,
            live.benchmark_completed_revision,
            live.benchmark_live_revision,
            tracked.completed_revision,
            tracked.live_revision,
            benchmark_snapshot.completed_revision,
            benchmark_snapshot.live_revision,
        ) && live.forming_minute == minute.value().to_string()
    });
    if let Some(live) = current_live {
        series.append_live_tail(live);
    }
    let header = rs_chart_header(&series)?;
    let live_tail = current_live.and_then(|_| {
        series
            .points
            .iter()
            .rev()
            .find(|point| {
                point.kind == crate::tui_rs_data::SeriesPointKind::Valid && point.value.is_some()
            })
            .copied()
    });
    Some(RSIntradayPanelModel {
        series,
        header,
        completed_len,
        completed_points,
        live_tail,
    })
}
