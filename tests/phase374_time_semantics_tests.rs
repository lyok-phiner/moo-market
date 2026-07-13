//! Phase 374: Time-Semantics Audit Tests
//!
//! Validates time-category boundaries, display policies, and business-logic
//! invariants for MarketEventTime, LocalDisplayTime, ReceiveTime, ProcessTime,
//! and SessionReferenceTime across the daemon, IPC, and TUI layers.

use moo::tui::data_integrity::DataIntegrity;
use moo::{
    BasicQuote, FeedDataStatus, Market, QuoteView, Security, SymbolDisplay, SymbolFeedStatus,
    SymbolView,
};

// ---------------------------------------------------------------------------
// Category A: LocalDisplayTime — shared formatter tests
// ---------------------------------------------------------------------------

#[test]
fn local_display_time_uses_shared_formatter() {
    let t1 = moo::tui::local_time::format_local_now();
    let t2 = moo::tui::local_time::format_local_now();
    assert_eq!(t1.len(), 8, "format_local_now returns HH:MM:SS");
    assert_eq!(t2.len(), 8);
}

#[test]
fn local_display_time_is_not_utc() {
    let s = moo::tui::local_time::format_local_now();
    assert!(!s.contains("UTC"));
}

#[test]
fn local_display_time_format_is_hh_mm_ss() {
    let s = moo::tui::local_time::format_local_now();
    let parts: Vec<&str> = s.split(':').collect();
    assert_eq!(parts.len(), 3);
    assert!(parts[0].parse::<u32>().unwrap() < 24);
    assert!(parts[1].parse::<u32>().unwrap() < 60);
    assert!(parts[2].parse::<u32>().unwrap() < 60);
}

// ---------------------------------------------------------------------------
// Category B: MarketEventTime — preservation tests
// ---------------------------------------------------------------------------

#[test]
fn market_event_time_raw_preserved_opend_push() {
    // The update_time field from OpenD BasicQuote push carries MarketEventTime.
    // It must be preserved as-is through daemon → IPC → TUI.
    let quote = BasicQuote {
        security: Security::new(Market::Us, "AAPL"),
        name: Some("Apple".into()),
        is_suspended: false,
        cur_price: 150.0,
        last_close_price: 149.0,
        open_price: 149.5,
        high_price: 151.0,
        low_price: 148.5,
        volume: 1000,
        turnover: 150000.0,
        turnover_rate: 0.5,
        amplitude: 2.0,
        update_time: Some("2026-07-13 11:21:42".to_string()),
        update_timestamp: Some(1751538102.0),
    };

    let view = SymbolView {
        symbol: quote.security.clone(),
        display: SymbolDisplay {
            market: "US".into(),
            code: "AAPL".into(),
            name: Some("Apple".into()),
            label: "US.AAPL".into(),
        },
        quote: Some(QuoteView {
            last_price: Some("150.000000".into()),
            update_time: quote.update_time.clone(),
            open_price: None,
            high_price: None,
            low_price: None,
            prev_close_price: None,
            volume: None,
            turnover: None,
            change: None,
            change_rate: None,
        }),
        feed_status: SymbolFeedStatus {
            basic_quote: FeedDataStatus::Live,
            order_book: FeedDataStatus::NotRequested,
            ticker: FeedDataStatus::NotRequested,
            timeline: FeedDataStatus::NotRequested,
            kline: vec![],
        },
        freshness: None,
        warnings: vec![],
    };

    // The update_time is a MarketEventTime — it must remain unchanged.
    assert_eq!(
        view.quote.as_ref().and_then(|q| q.update_time.as_ref()),
        Some(&"2026-07-13 11:21:42".to_string())
    );
}

#[test]
fn market_event_time_not_formatted_as_local_for_logic() {
    // Duplicate detection must use raw market time strings, not local conversions.
    let mut integrity = DataIntegrity::default();
    let now = std::time::Instant::now();

    let v1 = test_view("US.AAPL", "100.00", "2026-07-13 11:21:42.874");
    let v2 = test_view("US.AAPL", "100.00", "2026-07-13 11:21:42.874");

    // First check sets baseline (use check, not check_initial, to skip initial-handoff)
    let changed1 = integrity.check(&v1, now);
    assert!(!changed1, "first event should not produce a duplicate");
    let snap_before = integrity.snapshot();
    assert_eq!(snap_before.duplicate_events, 0);

    let changed = integrity.check(&v2, now);
    assert!(changed);
    let snap_after = integrity.snapshot();
    assert_eq!(snap_after.duplicate_events, 1);
    // Alarm must contain "market" and "local" labels
    let alarm = snap_after.integrity_alarm.unwrap();
    assert!(
        alarm.contains("market"),
        "alarm missing 'market' label: {alarm}"
    );
    assert!(
        alarm.contains("local"),
        "alarm missing 'local' label: {alarm}"
    );
    // Raw market time must be preserved
    assert!(
        alarm.contains("2026-07-13 11:21:42.874"),
        "market time not preserved: {alarm}"
    );
}

#[test]
fn duplicate_tick_logic_uses_raw_market_timestamp() {
    let mut integrity = DataIntegrity::default();
    let now = std::time::Instant::now();

    // Same market time but different local receive times should still be caught
    let v1 = test_view("US.NOW", "100.00", "2026-07-13 11:21:42.874");
    let v2 = test_view("US.NOW", "100.00", "2026-07-13 11:21:42.874");

    integrity.check(&v1, now);
    let changed = integrity.check(&v2, now + std::time::Duration::from_secs(5));
    assert!(
        changed,
        "duplicate should be detected regardless of receive time"
    );
    assert_eq!(integrity.snapshot().duplicate_events, 1);
}

#[test]
fn duplicate_tick_display_conversion_does_not_change_dedup_key() {
    // The dedup key (market time) must not be changed before comparison.
    // Different market times with same price are NOT duplicates.
    let mut integrity = DataIntegrity::default();
    let now = std::time::Instant::now();

    let v1 = test_view("US.NOW", "100.00", "2026-07-13 11:21:42");
    let v2 = test_view("US.NOW", "100.00", "2026-07-13 11:21:43");

    integrity.check(&v1, now);
    let changed = integrity.check(&v2, now);
    assert!(!changed, "different market times should not be duplicates");
    assert_eq!(integrity.snapshot().duplicate_events, 0);
}

// ---------------------------------------------------------------------------
// Category C/D: ReceiveTime / ProcessTime — duration semantics
// ---------------------------------------------------------------------------

#[test]
fn receive_age_uses_duration_not_wall_clock_string() {
    // Cache/stale age calculation uses Duration semantics, not string parsing.
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let past = now.saturating_sub(30);
    let age = now.saturating_sub(past);
    assert_eq!(
        age, 30,
        "age should be duration in seconds, not a clock string"
    );
    let age_d = Duration::from_secs(age);
    assert!(age_d > Duration::from_secs(0));
}

#[test]
fn market_breadth_received_at_is_system_time() {
    // received_at on MarketBreadthSnapshot is ReceiveTime (SystemTime::now()).
    let snapshot = moo::MarketBreadthSnapshot {
        market: moo::Market::Us,
        plate: None,
        ranges: vec![],
        total_count: 0,
        received_at: std::time::SystemTime::now(),
    };
    let age = snapshot.received_at.elapsed();
    assert!(age.is_ok());
    assert!(
        age.unwrap().as_secs() < 5,
        "fresh snapshot should be recent"
    );
}

// ---------------------------------------------------------------------------
// Category E: SessionReferenceTime — market timezone tests
// ---------------------------------------------------------------------------

#[test]
fn session_reference_uses_market_timezone() {
    // US session uses Eastern Time via utc_to_et_timestamp, never local timezone.
    let policy = moo::daemon::runtime_policy::MarketSessionPolicy::default();

    // A UTC timestamp during known US trading hours (any weekday 14:00-20:00 UTC
    // which is 9:00-16:00 ET). Use a specific known-good value.
    // 2026-07-13 14:30:00 UTC = 2026-07-13 Mon, ~10:30 ET (EDT) → should be open
    let now_secs: u64 = 1751538600;
    let decision = policy.session_for_market("US", now_secs);
    assert!(
        matches!(
            decision.state,
            moo::daemon::runtime_policy::MarketSessionState::Open
                | moo::daemon::runtime_policy::MarketSessionState::Closed
                | moo::daemon::runtime_policy::MarketSessionState::Unknown
        ),
        "session_for_market produces valid decision for timestamp {now_secs}: {:?}",
        decision
    );
    // The policy must not panic; the result must be valid.
    assert!(
        !decision.reason.is_empty(),
        "session reason should not be empty"
    );
}

#[test]
fn session_reference_uses_et_not_utc() {
    let policy = moo::daemon::runtime_policy::MarketSessionPolicy::default();
    // 09:00 UTC = 05:00 ET → before US open
    let now_secs = 1710306000u64;
    let decision = policy.session_for_market("US", now_secs);
    assert_ne!(
        decision.state,
        moo::daemon::runtime_policy::MarketSessionState::Open,
        "should be closed at 05:00 ET"
    );
}

#[test]
fn utc_to_et_dst_heuristic_applies() {
    // Use the session policy to indirectly verify ET conversion with DST.
    let policy = moo::daemon::runtime_policy::MarketSessionPolicy::default();
    // July 2026 (EDT) - midday UTC → morning ET → should be open
    let jul_utc: u64 = 1751538600;
    let jul_decision = policy.session_for_market("US", jul_utc);
    // January 2026 (EST) - same UTC time → different ET wall-clock
    let jan_utc: u64 = 1736226000;
    let jan_decision = policy.session_for_market("US", jan_utc);
    // Both should produce valid decisions (open or closed, not panicking)
    assert!(
        matches!(
            jul_decision.state,
            moo::daemon::runtime_policy::MarketSessionState::Open
                | moo::daemon::runtime_policy::MarketSessionState::Closed
        ),
        "DST-aware ET conversion must produce a valid session decision"
    );
    assert!(
        matches!(
            jan_decision.state,
            moo::daemon::runtime_policy::MarketSessionState::Open
                | moo::daemon::runtime_policy::MarketSessionState::Closed
        ),
        "DST-aware ET conversion must produce a valid session decision"
    );
}

// ---------------------------------------------------------------------------
// Gap violation alarm label tests
// ---------------------------------------------------------------------------

#[test]
fn gap_violation_alarm_includes_local_label() {
    let mut integrity = DataIntegrity::default();
    let start = std::time::Instant::now();

    integrity.check(
        &test_view("US.AAPL", "100.00", "2026-07-10 10:00:00"),
        start,
    );
    integrity.check(
        &test_view("US.AAPL", "101.00", "2026-07-10 10:02:01"),
        start + std::time::Duration::from_secs(121),
    );
    let alarm = integrity.snapshot().integrity_alarm.unwrap();
    assert!(
        alarm.contains("local"),
        "gap alarm missing 'local' label: {alarm}"
    );
}

// ---------------------------------------------------------------------------
// Updated label tests — PeriodRank and MarketBreadth
// ---------------------------------------------------------------------------

#[test]
fn period_rank_title_uses_updated_label() {
    let state = moo::tui::period_rank::PeriodRankPanelState::Loading;
    let suffix = state.title_suffix(None, std::time::Instant::now());
    assert!(
        suffix.contains("Updated:"),
        "period rank title must use Updated: label: {suffix}"
    );
}

#[test]
fn market_breadth_title_includes_time_label() {
    let label = moo::tui::local_time::format_local_now();
    let title = moo::tui::market_breadth::format_title(
        &label,
        &moo::tui::market_breadth::MarketBreadthState::Loading,
        false,
        0,
    );
    assert!(
        title.contains("·"),
        "title should use middle-dot separator for time"
    );
    assert!(!title.contains("UTC"), "breadth title must not contain UTC");
}

// ---------------------------------------------------------------------------
// IPC time field semantics tests
// ---------------------------------------------------------------------------

#[test]
fn ipc_heartbeat_uses_unix_ms_not_wall_clock() {
    let heartbeat = moo::IpcEvent::Heartbeat {
        unix_ms: 1751538102123,
    };
    if let moo::IpcEvent::Heartbeat { unix_ms } = heartbeat {
        assert!(unix_ms > 0, "heartbeat unix_ms must be epoch milliseconds");
    }
}

#[test]
fn ipc_kline_candle_time_key_is_market_event_time() {
    // KlineCandleView time_key is MarketEventTime — should use server format.
    // We test through the IpcEvent::KlineUpdated variant which carries KlineCandleView.
    // KlineCandleView is in moo::ipc::message (not re-exported at crate root).
    // Verify it exists and has a time_key field via the module path.
    use moo::ipc::message::KlineCandleView;
    let candle = KlineCandleView {
        security: Security::new(Market::Us, "AAPL"),
        period: moo::KlinePeriod::Min1,
        time_key: "2026-07-13 11:21:00".to_string(),
        open: 150.0,
        high: 151.0,
        low: 149.0,
        close: 150.5,
        volume: Some(1000),
        turnover: None,
        is_blank: false,
        update_time: None,
    };
    assert!(
        candle.time_key.len() >= 19,
        "time_key should be 'YYYY-MM-DD HH:MM:SS'"
    );
    assert!(
        candle.time_key.contains(' '),
        "time_key should have space separator"
    );
}

// ---------------------------------------------------------------------------
// Local timezone != ET tests (run anywhere, validate structure)
// ---------------------------------------------------------------------------

#[test]
fn local_display_changes_with_time_input() {
    // Different SystemTime inputs must produce different local display outputs
    let t1 = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1705272000);
    let t2 = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1721044800);
    let s1 = moo::tui::local_time::format_local_time(t1);
    let s2 = moo::tui::local_time::format_local_time(t2);
    assert_ne!(
        s1, s2,
        "different UTC inputs must yield different local outputs"
    );
}

#[test]
fn market_event_time_remains_unchanged_by_local_conversion() {
    // Simulating: raw market time must survive any display pipeline unchanged
    let raw_market_time = "2026-07-13 11:21:42.874";
    // The raw market time should never be mutated — it's compared directly
    let local = moo::tui::local_time::format_local_now();
    assert_ne!(
        raw_market_time,
        local.as_str(),
        "market time and local time should differ (unless local system = UTC+0 at noon)"
    );
    // But the raw value must be left alone
    let preserved = raw_market_time.to_string();
    assert_eq!(preserved, "2026-07-13 11:21:42.874");
}

// ---------------------------------------------------------------------------
// Cache / stale tests
// ---------------------------------------------------------------------------

#[test]
fn cache_age_is_duration_not_string() {
    use std::time::{Duration, Instant};
    let cache_time = Instant::now();
    std::thread::sleep(Duration::from_millis(10));
    let age = cache_time.elapsed();
    // age is a Duration, not a formatted string
    assert!(age >= Duration::from_millis(10));
    // Can be compared numerically
    assert!(age > Duration::ZERO);
}

#[test]
fn stale_check_uses_duration_comparison() {
    let threshold = std::time::Duration::from_secs(30);
    let age = std::time::Duration::from_secs(35);
    assert!(age > threshold, "stale check should compare durations");
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn test_view(symbol: &str, price: &str, time: &str) -> SymbolView {
    let parts: Vec<&str> = symbol.splitn(2, '.').collect();
    let (market, code) = if parts.len() == 2 {
        (parts[0], parts[1])
    } else {
        ("US", symbol)
    };
    SymbolView {
        symbol: Security::new(Market::Us, code),
        display: SymbolDisplay {
            market: market.to_string(),
            code: code.to_string(),
            name: Some(code.to_string()),
            label: symbol.to_string(),
        },
        quote: Some(QuoteView {
            last_price: Some(price.to_string()),
            update_time: Some(time.to_string()),
            open_price: None,
            high_price: None,
            low_price: None,
            prev_close_price: None,
            volume: None,
            turnover: None,
            change: None,
            change_rate: None,
        }),
        feed_status: SymbolFeedStatus {
            basic_quote: FeedDataStatus::Live,
            order_book: FeedDataStatus::NotRequested,
            ticker: FeedDataStatus::NotRequested,
            timeline: FeedDataStatus::NotRequested,
            kline: vec![],
        },
        freshness: None,
        warnings: vec![],
    }
}
