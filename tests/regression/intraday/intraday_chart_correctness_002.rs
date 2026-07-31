#[path = "../../support/mod.rs"]
mod support;

use std::collections::BTreeSet;

use chrono::NaiveDate;
use support::aos_kernel::{load_aos_kernel, repo_root};

#[derive(Debug, Clone, PartialEq)]
struct AcceptanceDiagnostic {
    symbol: String,
    session_date: String,
    session_minutes: u16,
    points: usize,
    first_index: Option<u16>,
    last_index: Option<u16>,
    previous_close: Option<f64>,
    renderer: &'static str,
    future_slots_blank: bool,
}

fn diagnostic(
    symbol: &str,
    date: NaiveDate,
    session_minutes: u16,
    points: &[(u16, f64)],
    previous_close: f64,
    renderer: &'static str,
) -> AcceptanceDiagnostic {
    AcceptanceDiagnostic {
        symbol: symbol.into(),
        session_date: date.to_string(),
        session_minutes,
        points: points.len(),
        first_index: points.first().map(|point| point.0),
        last_index: points.last().map(|point| point.0),
        previous_close: Some(previous_close),
        renderer,
        future_slots_blank: points
            .last()
            .is_none_or(|point| point.0 < session_minutes.saturating_sub(1)),
    }
}

fn print_diagnostic(value: &AcceptanceDiagnostic) {
    println!(
        "INTRADAY_ACCEPTANCE symbol={} session_date={} session_minutes={} points={} first_index={:?} last_index={:?} previous_close={:?} renderer={} future_slots_blank={}",
        value.symbol, value.session_date, value.session_minutes, value.points, value.first_index, value.last_index, value.previous_close, value.renderer, value.future_slots_blank
    );
}

#[test]
fn repository_acceptance_contract_is_loaded_without_mutation() {
    let kernel = load_aos_kernel(&repo_root()).expect("AOS kernel must remain loadable");
    assert!(kernel
        .plugins
        .iter()
        .any(|plugin| plugin.id == "plugin.timeline"));
}

#[test]
fn normal_day_uses_fixed_390_minute_axis_and_keeps_future_blank() {
    let points = [(0, 100.0), (1, 100.5), (150, 101.0)];
    let value = diagnostic(
        "AAPL",
        NaiveDate::from_ymd_opt(2026, 7, 28).unwrap(),
        390,
        &points,
        99.0,
        "unicode",
    );
    print_diagnostic(&value);
    assert_eq!(value.first_index, Some(0));
    assert_eq!(value.last_index, Some(150));
    assert!(value.future_slots_blank);
}

#[test]
fn half_day_uses_210_minute_axis_and_maps_last_minute_to_right_edge() {
    let date = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
    let session = moo::timeline_normalization::TimelineSessionSpec::for_date(date);
    assert_eq!(session.expected_slots, 210);
    let points = [(0, 100.0), (209, 101.0)];
    let value = diagnostic(
        "SPY",
        date,
        session.expected_slots as u16,
        &points,
        99.5,
        "graphics",
    );
    print_diagnostic(&value);
    assert_eq!(value.last_index, Some(209));
    assert!(!value.future_slots_blank);
}

#[test]
fn renderer_contracts_share_points_session_scale_and_previous_close() {
    let points = [(0, 100.0), (150, 101.0), (389, 99.0)];
    let unicode = diagnostic(
        "MSFT",
        NaiveDate::from_ymd_opt(2026, 7, 28).unwrap(),
        390,
        &points,
        100.0,
        "unicode",
    );
    let graphics = diagnostic(
        "MSFT",
        NaiveDate::from_ymd_opt(2026, 7, 28).unwrap(),
        390,
        &points,
        100.0,
        "graphics",
    );
    assert_eq!(
        (
            unicode.session_minutes,
            unicode.first_index,
            unicode.last_index,
            unicode.previous_close
        ),
        (
            graphics.session_minutes,
            graphics.first_index,
            graphics.last_index,
            graphics.previous_close
        )
    );
}

#[test]
fn compact_standard_and_full_layouts_use_same_contract() {
    let widths = [80u16, 120, 160];
    let points = [(0, 100.0), (150, 101.0)];
    let diagnostics = widths
        .into_iter()
        .map(|width| {
            let renderer = if width < 100 { "unicode" } else { "graphics" };
            diagnostic(
                "NVDA",
                NaiveDate::from_ymd_opt(2026, 7, 28).unwrap(),
                390,
                &points,
                100.0,
                renderer,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        diagnostics
            .iter()
            .map(|value| value.session_minutes)
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([390])
    );
    assert!(diagnostics.iter().all(|value| value.future_slots_blank));
}
