//! Architecture guard tests: no hardcoding in daemon production modules.

use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_file(rel: &str) -> String {
    let path = repo_root().join(rel);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
}

fn non_test_part(source: &str) -> &str {
    let test_start = source.find("#[cfg(test)]").unwrap_or(source.len());
    &source[..test_start]
}

fn service_decomposition_modules() -> &'static [&'static str] {
    &[
        "crates/moo-daemon-core/src/daemon/service.rs",
        "crates/moo-daemon-core/src/daemon/service_client.rs",
        "crates/moo-daemon-core/src/daemon/service_core.rs",
        "crates/moo-daemon-core/src/daemon/service_drainers.rs",
        "crates/moo-daemon-core/src/daemon/service_drainers_basic.rs",
        "crates/moo-daemon-core/src/daemon/service_drainers_kline.rs",
        "crates/moo-daemon-core/src/daemon/service_drainers_order_book.rs",
        "crates/moo-daemon-core/src/daemon/service_drainers_ticker.rs",
        "crates/moo-daemon-core/src/daemon/service_drainers_timeline.rs",
        "crates/moo-daemon-core/src/daemon/service_fanout.rs",
        "crates/moo-daemon-core/src/daemon/service_feed_leases.rs",
        "crates/moo-daemon-core/src/daemon/service_helpers.rs",
        "crates/moo-daemon-core/src/daemon/service_market_data.rs",
        "crates/moo-daemon-core/src/daemon/service_market_data_candles.rs",
        "crates/moo-daemon-core/src/daemon/service_market_data_quote.rs",
        "crates/moo-daemon-core/src/daemon/service_opend_feeds.rs",
        "crates/moo-daemon-core/src/daemon/service_persistence.rs",
        "crates/moo-daemon-core/src/daemon/service_refresh.rs",
        "crates/moo-daemon-core/src/daemon/service_snapshot.rs",
        "crates/moo-daemon-core/src/daemon/service_startup.rs",
        "crates/moo-daemon-core/src/daemon/service_status.rs",
        "crates/moo-daemon-core/src/daemon/service_subscriptions.rs",
        "crates/moo-daemon-core/src/daemon/service_types.rs",
        "crates/moo-daemon-core/src/daemon/service_watchlist.rs",
    ]
}

const DAEMON_PRODUCTION: &[&str] = &[
    "crates/moo-daemon-core/src/daemon/service.rs",
    "crates/moo-daemon-core/src/daemon/service_client.rs",
    "crates/moo-daemon-core/src/daemon/service_core.rs",
    "crates/moo-daemon-core/src/daemon/service_drainers.rs",
    "crates/moo-daemon-core/src/daemon/service_drainers_basic.rs",
    "crates/moo-daemon-core/src/daemon/service_drainers_kline.rs",
    "crates/moo-daemon-core/src/daemon/service_drainers_order_book.rs",
    "crates/moo-daemon-core/src/daemon/service_drainers_ticker.rs",
    "crates/moo-daemon-core/src/daemon/service_drainers_timeline.rs",
    "crates/moo-daemon-core/src/daemon/service_fanout.rs",
    "crates/moo-daemon-core/src/daemon/service_feed_leases.rs",
    "crates/moo-daemon-core/src/daemon/service_helpers.rs",
    "crates/moo-daemon-core/src/daemon/service_market_data.rs",
    "crates/moo-daemon-core/src/daemon/service_market_data_candles.rs",
    "crates/moo-daemon-core/src/daemon/service_market_data_quote.rs",
    "crates/moo-daemon-core/src/daemon/service_opend_feeds.rs",
    "crates/moo-daemon-core/src/daemon/service_persistence.rs",
    "crates/moo-daemon-core/src/daemon/service_refresh.rs",
    "crates/moo-daemon-core/src/daemon/service_snapshot.rs",
    "crates/moo-daemon-core/src/daemon/service_startup.rs",
    "crates/moo-daemon-core/src/daemon/service_status.rs",
    "crates/moo-daemon-core/src/daemon/service_subscriptions.rs",
    "crates/moo-daemon-core/src/daemon/service_types.rs",
    "crates/moo-daemon-core/src/daemon/service_watchlist.rs",
    "crates/moo-daemon-core/src/daemon/runtime_policy.rs",
    "crates/moo-daemon-core/src/daemon/runtime_policy_time.rs",
    "crates/moo-daemon-core/src/daemon/lifecycle.rs",
    "crates/moo-daemon-core/src/daemon/lifecycle_config.rs",
    "crates/moo-daemon-core/src/daemon/lifecycle_socket.rs",
    "crates/moo-daemon-core/src/daemon/fanout.rs",
    "crates/moo-daemon-core/src/daemon/view.rs",
    "crates/moo-daemon-core/src/daemon/watchlist.rs",
    "crates/moo-daemon-core/src/daemon/watchlist_cache.rs",
    "crates/moo-daemon-core/src/daemon/watchlist_custom_groups.rs",
    "crates/moo-daemon-core/src/daemon/watchlist_ignore.rs",
    "crates/moo-daemon-core/src/daemon/watchlist_selection.rs",
    "crates/moo-daemon-core/src/daemon/watchlist_validation.rs",
    "crates/moo-subscription-runtime/src/subscription_table.rs",
    "crates/moo-daemon-core/src/daemon/snapshot_cache.rs",
    "crates/moo-daemon-core/src/daemon/stats.rs",
    "crates/moo-subscription-runtime/src/feed_lease.rs",
    "crates/moo-daemon-core/src/daemon/persistence.rs",
];

#[test]
fn no_hardcoded_dates_in_daemon_production() {
    let forbidden = ["\"2026-01-01\"", "\"2026-12-31\""];
    for rel in DAEMON_PRODUCTION {
        let full = read_file(rel);
        let source = non_test_part(&full);
        for pat in &forbidden {
            assert!(!source.contains(pat), "Date '{pat}' in {rel}");
        }
    }
}

#[test]
fn no_hardcoded_stock_symbols_in_daemon_production() {
    let forbidden = ["\"AAPL\"", "\"NVDA\"", "\"GTLB\"", "\"META\""];
    for rel in DAEMON_PRODUCTION {
        let full = read_file(rel);
        let source = non_test_part(&full);
        for sym in &forbidden {
            assert!(!source.contains(sym), "Symbol '{sym}' in {rel}");
        }
    }
}

#[test]
fn no_custom_group_names_in_daemon_production() {
    let forbidden = ["\"RustTest\"", "\"Default\""];
    for rel in DAEMON_PRODUCTION {
        let full = read_file(rel);
        let source = non_test_part(&full);
        for name in &forbidden {
            assert!(!source.contains(name), "Group name '{name}' in {rel}");
        }
    }
}

#[test]
fn no_raw_protocol_id_literals_in_daemon_service() {
    for rel in service_decomposition_modules() {
        let source = read_file(rel);
        for (i, line) in source.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") || trimmed.starts_with("/*") {
                continue;
            }
            for pid in &["3110u32", "3103u32", "3222u32"] {
                if trimmed.contains(pid) {
                    panic!(
                        "Raw protocol ID '{pid}' in {rel} on line {}: {}",
                        i + 1,
                        trimmed
                    );
                }
            }
        }
    }
}

#[test]
fn no_connection_literals_in_daemon_service() {
    let source = read_file("crates/moo-daemon-core/src/daemon/service.rs");
    assert!(!source.contains("\"127.0.0.1\""), "Hardcoded OpenD host");
    assert!(!source.contains("11111"), "Hardcoded OpenD port number");
    assert!(
        !source.contains("\"/tmp/moo.sock\""),
        "Hardcoded socket path"
    );
}

#[test]
fn qot_request_history_kl_proto_id_in_opend_module() {
    let source = read_file("src/opend/request_history_kline.rs");
    assert!(
        source.contains("3103"),
        "3103 must be defined in request_history_kline.rs"
    );
}

#[test]
fn no_qot_get_kl_in_daemon_service() {
    for rel in service_decomposition_modules() {
        let source = read_file(rel);
        assert!(
            !source.contains("QOT_GET_KL"),
            "QOT_GET_KL referenced in {rel}"
        );
    }
}

#[test]
fn service_decomposition_line_count_does_not_regress() {
    let service = read_file("crates/moo-daemon-core/src/daemon/service.rs");
    let service_line_count = service.lines().count();
    assert!(
        service_line_count <= 400,
        "service.rs facade line count must stay <=400 after Phase 220: {service_line_count} > 400"
    );

    for rel in service_decomposition_modules()
        .iter()
        .copied()
        .filter(|rel| *rel != "crates/moo-daemon-core/src/daemon/service.rs")
    {
        let line_count = read_file(rel).lines().count();
        let cap = match rel {
            // Phase 468A2: rate-limit state + timeline + single-flight added ~247 lines
            "crates/moo-daemon-core/src/daemon/service_watchlist.rs" => 600,
            // BUGFIX-B04: late-join snapshot delivery added lease-orchestration lines
            "crates/moo-daemon-core/src/daemon/service_feed_leases.rs" => 430,
            // v0.0.6 freeze: service wiring grew with the static-metadata /
            // rolling-3m series; recorded as a GOV-003 split candidate.
            "crates/moo-daemon-core/src/daemon/service_core.rs" => 440,
            // v0.0.6 freeze: fanout + candle orchestration grew with the
            // canonical candle / rolling-3m series; GOV-003 candidates.
            "crates/moo-daemon-core/src/daemon/service_fanout.rs" => 520,
            "crates/moo-daemon-core/src/daemon/service_market_data_candles.rs" => 670,
            _ => 400,
        };
        assert!(
            line_count <= cap,
            "service decomposition module {rel} must stay <={cap} lines, got {line_count}"
        );
    }
}

#[test]
fn latest_quote_policy_module_has_no_hidden_history_fallback_tokens() {
    let source = read_file("crates/moo-daemon-core/src/daemon/service_market_data_quote.rs");
    for token in [
        "PreviousTradingDayHistory",
        "fallback_time",
        "fallback_source",
        "fallback_reason",
        "request_history_kline",
        "KlinePeriod::Day",
        "candles_view",
    ] {
        assert!(
            !source.contains(token),
            "latest quote policy module must not contain hidden history fallback token {token}"
        );
    }
}

#[test]
fn market_data_cache_modules_have_no_hidden_latest_fallback_tokens() {
    for rel in [
        "crates/moo-daemon-core/src/daemon/service_market_data_candles.rs",
        "crates/moo-daemon-core/src/daemon/service_snapshot.rs",
    ] {
        let source = read_file(rel);
        for token in [
            "PreviousTradingDayHistory",
            "fallback_time = Some",
            "fallback_source = Some",
            "fallback_reason = Some",
            "previous_trading_day_quote_display",
            "select_previous_trading_day_fallback_bar",
        ] {
            assert!(
                !source.contains(token),
                "market-data cache module {rel} must not contain hidden latest fallback token {token}"
            );
        }
    }
}

#[test]
fn candle_history_module_uses_explicit_request_history_path() {
    let source = read_file("crates/moo-daemon-core/src/daemon/service_market_data_candles.rs");
    assert!(
        source.contains("request_history_kline"),
        "candle/history module must keep explicit RequestHistoryKL fetch path"
    );
    assert!(
        source.contains("GetCandlesView cache miss fetch failed"),
        "candle/history module must preserve explicit cache-miss error status"
    );
}

#[test]
fn candles_view_accepts_passthrough_params() {
    let source = read_file("crates/moo-daemon-core/src/daemon/service_market_data_candles.rs");
    assert!(
        source.contains("security: Security"),
        "candles_view must accept Security"
    );
    assert!(
        source.contains("period: KlinePeriod"),
        "candles_view must accept KlinePeriod"
    );
    assert!(
        source.contains("limit: usize"),
        "candles_view must accept limit"
    );
}

#[test]
fn no_gui_files() {
    let root = repo_root();
    assert!(!root.join("src/gui.rs").exists(), "gui.rs must not exist");
    assert!(
        !root.join("src/panels.rs").exists(),
        "panels.rs must not exist"
    );
    assert!(!root.join("src/chart").exists(), "chart/ must not exist");
    assert!(
        !root.join("src/bin/moo-gui.rs").exists(),
        "moo-gui binary must not exist"
    );
}

#[test]
fn no_unbounded_loop_in_daemon_service() {
    let full = read_file("crates/moo-daemon-core/src/daemon/service.rs");
    let source = non_test_part(&full);
    assert!(!source.contains("loop {"), "Unbounded loop in service.rs");
}

#[test]
fn no_raw_timezone_offset_in_daemon_service() {
    let source = read_file("crates/moo-daemon-core/src/daemon/service.rs");
    // The service should not contain raw timezone offsets like -5 or -4
    // These belong in the runtime_policy module
    assert!(
        !source.contains("utc_offset_hours"),
        "timezone offset in service.rs"
    );
    assert!(!source.contains("ET\""), "ET string in service.rs");
}

#[test]
fn no_raw_market_hours_in_daemon_service() {
    let source = read_file("crates/moo-daemon-core/src/daemon/service.rs");
    // Market hours like 09:30 or 16:00 should not appear in service.rs
    assert!(
        !source.contains("09:30"),
        "market hours string in service.rs"
    );
    assert!(
        !source.contains("16:00"),
        "market hours string in service.rs"
    );
}

#[test]
fn no_us_only_assumption_in_generic_path() {
    let source = read_file("crates/moo-daemon-core/src/daemon/service.rs");
    // The service must not assume all symbols are US
    assert!(
        !source.contains("symbol.market == Market::Us"),
        "US-only assumption in service.rs"
    );
}
