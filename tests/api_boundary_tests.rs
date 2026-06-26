use moo::{Market, MarketStateKind, Security};

const FORBIDDEN_TOKENS: &[&str] = &[
    "opend",
    "OpendRequester",
    "OpendTransport",
    "OpendRateLimit",
    "MooClient",
    "transport.request",
    "raw_request",
    "Qot_",
    "proto::",
    "subscribe_push_stream",
    "get_basic_quote",
    "init_connect",
];

fn scan_file_for_forbidden(path: &std::path::Path, label: &str) {
    let source = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    for token in FORBIDDEN_TOKENS {
        assert!(
            !source.contains(token),
            "{label} contains forbidden OpenD token: {token}"
        );
    }
}

#[test]
fn architecture_guard_gui_binary_does_not_access_opend_directly() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    scan_file_for_forbidden(
        &repo_root.join("src/bin/moo-gui.rs"),
        "GUI iced binary (src/bin/moo-gui.rs)",
    );
}

#[test]
fn architecture_guard_gui_bootstrap_binary_does_not_access_opend() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    scan_file_for_forbidden(
        &repo_root.join("src/bin/moo-gui-bootstrap.rs"),
        "GUI bootstrap binary (src/bin/moo-gui-bootstrap.rs)",
    );
}

/// Check that `SubscribeEvents` only appears in allowed files.
/// Allowed: canonical event reader in moo-gui.rs, test helper code.
/// Forbidden: gui_client, panels, gui, chart modules, bootstrap path.
#[test]
fn architecture_guard_subscribe_events_only_in_canonical_path() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));

    // Files that are allowed to contain SubscribeEvents
    let allowed_files = [
        "src/bin/moo-gui.rs", // canonical event reader
    ];

    // Files that must NOT contain SubscribeEvents
    let forbidden_files = [
        "src/gui_client.rs",            // one-shot IPC helpers only
        "src/gui.rs",                   // store/event dispatch only
        "src/panels.rs",                // panel rendering only
        "src/chart/candle.rs",          // chart rendering only
        "src/chart/timeline.rs",        // chart rendering only
        "src/client.rs",                // API client
        "src/bin/moo-gui-bootstrap.rs", // bootstrap probe
    ];

    // Skip welcome/per-file header lines that contain "SubscribeEvents" only
    // in narrative comments (e.g. "does NOT use SubscribeEvents").
    // We look for actual IPC usage patterns.
    let ipc_patterns = ["IpcRequest::SubscribeEvents", "SubscribeEvents {"];

    // Check forbidden files first
    for rel_path in &forbidden_files {
        let path = repo_root.join(rel_path);
        if path.exists() {
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            for pattern in &ipc_patterns {
                assert!(
                    !source.contains(pattern),
                    "SubscribeEvents IPC usage ('{}') found in forbidden file: {}",
                    pattern,
                    rel_path
                );
            }
        }
    }

    // Count occurrences in allowed files using the same patterns
    let mut total_allowed = 0;
    for rel_path in &allowed_files {
        let path = repo_root.join(rel_path);
        if path.exists() {
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            for pattern in &ipc_patterns {
                total_allowed += source.matches(pattern).count();
            }
        }
    }

    // SubscribeEvents should appear in the canonical event reader (at least once)
    assert!(
        total_allowed >= 1,
        "SubscribeEvents IPC usage not found in canonical event reader"
    );
}

#[test]
fn architecture_guard_gui_module_does_not_access_opend() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    scan_file_for_forbidden(&repo_root.join("src/gui.rs"), "GUI module (src/gui.rs)");
}

#[test]
fn architecture_guard_gui_client_does_not_access_opend() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    scan_file_for_forbidden(
        &repo_root.join("src/gui_client.rs"),
        "GUI client module (src/gui_client.rs)",
    );
}

#[test]
fn architecture_guard_panels_does_not_access_opend() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    scan_file_for_forbidden(
        &repo_root.join("src/panels.rs"),
        "Panels module (src/panels.rs)",
    );
}

#[test]
fn architecture_guard_chart_candle_does_not_access_opend() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    scan_file_for_forbidden(
        &repo_root.join("src/chart/candle.rs"),
        "Chart candle module (src/chart/candle.rs)",
    );
}

#[test]
fn architecture_guard_chart_timeline_does_not_access_opend() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    scan_file_for_forbidden(
        &repo_root.join("src/chart/timeline.rs"),
        "Chart timeline module (src/chart/timeline.rs)",
    );
}

#[test]
fn architecture_guard_reference_lines_does_not_access_opend() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    scan_file_for_forbidden(
        &repo_root.join("src/gui/reference_lines.rs"),
        "Reference lines module (src/gui/reference_lines.rs)",
    );
}

/// Verify no polling timer patterns in GUI modules.
/// Legitimate: event reader subscription (Subscription::run_with), reconnection backoff (Duration).
/// Forbidden: time::every, tokio::time::interval, Subscription::run_with_id used for periodic fetch
/// outside the canonical event reader stream.
#[test]
fn architecture_guard_no_polling_in_gui_modules() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));

    // Polling tokens to flag in non-event-reader files
    let polling_tokens = [
        "time::every",
        "tokio::time::interval",
        "Subscription::run_with_id",
    ];

    // Files that are checked for polling tokens
    let check_files = [
        "src/gui_client.rs",
        "src/panels.rs",
        "src/chart/candle.rs",
        "src/chart/timeline.rs",
        "src/gui.rs",
    ];

    for rel_path in &check_files {
        let path = repo_root.join(rel_path);
        if path.exists() {
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            for token in &polling_tokens {
                assert!(
                    !source.contains(token),
                    "Polling pattern '{}' found in {} — only the canonical event reader in \
                     moo-gui.rs may use subscription-based event delivery",
                    token,
                    rel_path
                );
            }
        }
    }

    // moo-gui-bootstrap.rs may use Duration for bounded cycles (legitimate probe)
    // moo-gui.rs may use Duration for reconnection backoff (legitimate)
}

/// Verify the main watch layout does not render log/diagnostics panels.
/// Logs and event diagnostics must not appear on the main watch page.
#[test]
fn architecture_guard_main_layout_no_logs() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));

    // Files that must NOT contain log/diagnostics rendering calls on main page
    let main_files = ["src/bin/moo-gui.rs", "src/panels.rs"];

    // The main view must not call render_event_stream_panel for the main page.
    // It's acceptable for the function to exist (can be used elsewhere) but
    // the main layout's right panel must not call it.
    for rel_path in &main_files {
        let path = repo_root.join(rel_path);
        if path.exists() {
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            // Check for any call to the event stream panel renderer (not definition)
            assert!(
                !source.contains("render_event_stream_panel("),
                "render_event_stream_panel call found in {} — logs/diagnostics should not appear \
                 on the main watch page",
                rel_path
            );
        }
    }
}

/// Verify the main watch layout does not render the 行情摘要 (live quotes) panel.
/// The right panel should show order book + ticker only, not a separate quotes summary.
#[test]
fn architecture_guard_main_layout_no_quotes_summary() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));

    // The main view must not call render_live_quotes_panel on the main page.
    let main_files = ["src/bin/moo-gui.rs", "src/panels.rs"];

    for rel_path in &main_files {
        let path = repo_root.join(rel_path);
        if path.exists() {
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            // Check for render_live_quotes_panel call (not definition)
            // We look for the pattern used to call it: `render_live_quotes_panel(`
            assert!(
                !source.contains("render_live_quotes_panel("),
                "render_live_quotes_panel call found in {} — quotes summary should not appear \
                 on the main watch page",
                rel_path
            );
        }
    }
}

/// Verify main layout places bottom data panel before status bar.
/// The main view must call render_bottom_data_panel and render_bottom_status_bar
/// in the correct order (data panel before status bar).
#[test]
fn architecture_guard_main_layout_has_bottom_data_before_status() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let path = repo_root.join("src/bin/moo-gui.rs");
    if path.exists() {
        let source = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        // The view() function should call render_bottom_data_panel before
        // render_bottom_status_bar.
        // We find the first occurrence of each function call.
        // The main view call (line ~619) should be before status bar (line ~625).
        // Test occurrences at line ~3300+ should not affect this check.
        let data_pos = source.find("render_bottom_data_panel");
        let status_pos = source.find("render_bottom_status_bar");
        assert!(
            data_pos.is_some(),
            "render_bottom_data_panel not found in moo-gui.rs"
        );
        assert!(
            status_pos.is_some(),
            "render_bottom_status_bar not found in moo-gui.rs"
        );
        assert!(
            data_pos.unwrap() < status_pos.unwrap(),
            "render_bottom_data_panel must appear before render_bottom_status_bar \
             in the main layout (data before status)"
        );
    }
}

/// Verify center chart panel does not render order book or ticker.
/// Center panel should own only charts and chart controls.
#[test]
fn architecture_guard_center_panel_no_order_flow() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let path = repo_root.join("src/panels.rs");
    if path.exists() {
        let source = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        // render_center_chart_panel must not call order-book or ticker renderers
        // We need to be careful: the function body should not contain these calls.
        // Find the function and check its body.
        if let Some(start) = source.find("pub fn render_center_chart_panel") {
            // Find the end of this function by looking for the next pub fn or test
            let body = if let Some(end) = source[start..].find("/// Right order-flow panel") {
                &source[start..start + end]
            } else {
                &source[start..]
            };
            assert!(
                !body.contains("render_order_book_panel("),
                "render_center_chart_panel must not call render_order_book_panel"
            );
            assert!(
                !body.contains("render_ticker_panel("),
                "render_center_chart_panel must not call render_ticker_panel"
            );
        }
    }
}

/// Verify right order-flow panel does not render charts.
/// Right panel should own only order book and ticker.
#[test]
fn architecture_guard_right_panel_no_charts() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let path = repo_root.join("src/panels.rs");
    if path.exists() {
        let source = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        if let Some(start) = source.find("pub fn render_right_order_flow_panel") {
            let body = if let Some(end) = source[start..].find("/// Full right panel") {
                &source[start..start + end]
            } else {
                &source[start..]
            };
            assert!(
                !body.contains("render_candles_panel("),
                "render_right_order_flow_panel must not call render_candles_panel"
            );
            assert!(
                !body.contains("render_timeline_panel("),
                "render_right_order_flow_panel must not call render_timeline_panel"
            );
            assert!(
                !body.contains("render_candlestick_chart_panel("),
                "render_right_order_flow_panel must not call render_candlestick_chart_panel"
            );
            assert!(
                !body.contains("render_timeline_chart_panel("),
                "render_right_order_flow_panel must not call render_timeline_chart_panel"
            );
        }
    }
}

#[test]
fn domain_types_do_not_require_generated_proto() {
    let security = Security::new(Market::Us, "AAPL");
    assert_eq!(security.code, "AAPL");
}

#[test]
fn unknown_market_state_is_preserved() {
    let state = moo::opend::market_state::map_market_state(123456);
    assert_eq!(state, MarketStateKind::Unknown(123456));
}

/// Verify GUI modules do not locally derive market-data semantic fields.
/// Market-data fields (涨跌, 涨跌幅, change, percent change, etc.) must come
/// from OpenD -> daemon -> IPC/view model. The GUI may only format/display
/// already-provided official fields.
///
/// GUI-local calculations are allowed only for display-only geometry or
/// UI-local presentation (chart coordinates, visible windows, hover indexing,
/// text formatting). Market-data semantics must not be derived or computed.
#[test]
fn architecture_guard_gui_does_not_derive_market_change_fields() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));

    // Suspicious patterns that indicate GUI-side derivation of market-data fields.
    let forbidden_patterns = [
        "last_price - previous_close",
        "last_price - prev_close",
        "previous_close - last_price",
        "prev_close - last_price",
        "/ previous_close",
        "/ prev_close",
        "ReferenceLineChange",
        "derive_reference_line_change",
        "reference_line_change_text",
        "local_change",
        "percent_change",
        "price_change",
    ];

    // GUI-side files to check (not daemon or OpenD modules).
    let check_files = [
        "src/bin/moo-gui.rs",
        "src/gui.rs",
        "src/gui/reference_lines.rs",
        "src/panels.rs",
        "src/chart/candle.rs",
        "src/chart/timeline.rs",
    ];

    for rel_path in &check_files {
        let path = repo_root.join(rel_path);
        if path.exists() {
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            for pattern in &forbidden_patterns {
                assert!(
                    !source.contains(pattern),
                    "GUI-side market-data derivation pattern '{}' found in {} — \
                     all market-data semantic fields must come from OpenD/daemon/IPC, \
                     not local calculation",
                    pattern,
                    rel_path
                );
            }
        }
    }
}

/// Verify that the normal GUI startup path does not *call* the legacy fallback
/// `bootstrap_select_symbol_or_aapl` (which returns US.AAPL for empty watchlists).
/// The legacy function is *defined* in gui.rs but must not be *called* from
/// normal startup code. It is only called by the bootstrap probe.
#[test]
fn architecture_guard_no_fake_symbol_fallback_in_normal_gui_startup() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));

    // Check files that should NOT call the legacy fallback.
    // gui.rs is excluded because it defines the function (definition is fine).
    let check_files = [
        "src/bin/moo-gui.rs",
        "src/gui_client.rs",
        "src/gui/reference_lines.rs",
        "src/panels.rs",
    ];

    // The legacy fallback function name must NOT appear in normal startup files
    // (except its definition in gui.rs and its call in the bootstrap probe).
    let forbidden_pattern = "bootstrap_select_symbol_or_aapl";

    for rel_path in &check_files {
        let path = repo_root.join(rel_path);
        if path.exists() {
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            assert!(
                !source.contains(forbidden_pattern),
                "Legacy fallback call '{}' found in normal startup file '{}' — \
                 normal GUI startup must not use fallback symbol selection. \
                 Use first_watchlist_symbol() instead.",
                forbidden_pattern,
                rel_path
            );
        }
    }
}
