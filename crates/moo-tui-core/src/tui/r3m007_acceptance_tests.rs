//! R3M-007 — final integration acceptance.
//!
//! One compact end-to-end proof per surface: a normal TUI live-update event
//! carrying `rolling_3m_pct` reaches BOTH the watchlist row model and the ETF
//! quote model, and each surface renders `+0.42%` at widths where its R3M
//! column is visible (watchlist: breadth-hidden layout, inner ≥28; ETF:
//! column ≥22). `None` propagates to a `-` cell, never `0.00%`.

use super::*;
use crate::tui::app::app_live::test_support::apply_live_update_for_test;
use crate::tui::app::App;
use crate::tui::ipc::{TuiIpcClient, TuiLiveUpdate};
use crate::tui::model::{
    DataState, LiveRowState, LoadedViewModel, SelectedSymbolDetail, StatusSummary,
    WatchlistTableRow,
};
use crate::tui::render;
use moo::{IpcEvent, Market, SymbolDisplay};
use ratatui::{backend::TestBackend, Terminal};

fn sec(code: &str) -> moo::Security {
    moo::Security::new(Market::Us, code)
}

fn symbol_view(code: &str, pct: Option<f64>) -> moo::SymbolView {
    moo::SymbolView {
        symbol: sec(code),
        display: SymbolDisplay {
            market: "US".into(),
            code: code.into(),
            name: Some(code.into()),
            label: format!("US.{code}"),
        },
        quote: Some(moo::QuoteView {
            last_price: Some("100.00".into()),
            change_rate: Some("1.00%".into()),
            update_time: None,
            open_price: None,
            high_price: None,
            low_price: None,
            prev_close_price: None,
            volume: None,
            turnover: None,
            change: None,
        }),
        feed_status: moo::SymbolFeedStatus {
            basic_quote: moo::FeedDataStatus::Live,
            order_book: moo::FeedDataStatus::NotRequested,
            ticker: moo::FeedDataStatus::NotRequested,
            timeline: moo::FeedDataStatus::NotRequested,
            kline: Vec::new(),
        },
        freshness: None,
        warnings: Vec::new(),
        rolling_3m_pct: pct,
    }
}

/// App with SPY present in the custom-group watchlist AND as an ETF member.
fn dual_consumer_app(pct: Option<f64>) -> App {
    let mut app = App::new(TuiIpcClient::new("/tmp/r3m007-test.sock"));
    app.etf_market.members = vec![sec("SPY")];
    app.active_custom_group_members.insert(sec("SPY"));

    let details = vec![SelectedSymbolDetail {
        security: sec("SPY"),
        symbol: "SPY".into(),
        name: "SPY".into(),
        snapshot: "live".into(),
        snapshot_source: "live".into(),
        last: "100.00".into(),
        change: "+1.00".into(),
        change_rate: "+1.00%".into(),
        open: "--".into(),
        high: "--".into(),
        low: "--".into(),
        prev_close: "--".into(),
        volume: "--".into(),
        turnover: "--".into(),
        turnover_rate: "--".into(),
        amplitude: "--".into(),
        updated_at: "-".into(),
        candles: Vec::new(),
        errors: vec![],
    }];
    let rows = vec![WatchlistTableRow {
        security: sec("SPY"),
        symbol: "SPY".into(),
        last: "100.00".into(),
        change: "+1.00".into(),
        change_rate: "+1.00%".into(),
        snapshot_source: "live".into(),
        min3: "-".into(),
        min15: "-".into(),
        min60: "-".into(),
        errors: "-".into(),
        live_state: LiveRowState::Live,
        rolling_3m_pct: None,
    }];
    app.state = ScreenState::Loaded {
        model: LoadedViewModel {
            membership_generation: Some(1),
            rows,
            details,
            status: StatusSummary {
                connection: String::new(),
                subscription_count: String::new(),
                subscriber_count: String::new(),
                startup_feed: String::new(),
                last_refresh: String::new(),
            },
            data_state: DataState::Ok,
            empty_message: None,
        },
        last_error: None,
    };

    // Normal live ingestion path (R3M-004 propagation).
    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("SPY", pct))),
    );
    app
}

fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
    let buf = terminal.backend().buffer().clone();
    let mut t = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            t.push(buf[(x, y)].symbol().chars().next().unwrap_or(' '));
        }
        t.push('\n');
    }
    t
}

#[test]
fn r3m007_event_reaches_both_models_and_both_renderers() {
    let app = dual_consumer_app(Some(0.42));

    // Model boundary: both consumers received the identical numeric value.
    let row_pct = match &app.state {
        ScreenState::Loaded { model, .. } => model.rows[0].rolling_3m_pct,
        _ => panic!("loaded state expected"),
    };
    assert_eq!(row_pct, Some(0.42), "watchlist model");
    assert_eq!(
        app.etf_market
            .quotes
            .get(&sec("SPY"))
            .unwrap()
            .rolling_3m_pct,
        Some(0.42),
        "ETF model"
    );

    // Render boundary A — the shared stack reserves 31 outer columns (inner
    // 29), so the standard symbol/price/change/3m fields remain visible.
    let mut terminal = Terminal::new(TestBackend::new(56, 24)).unwrap();
    terminal.draw(|frame| render::draw(frame, &app)).unwrap();
    let watchlist_text = {
        let buf = terminal.backend().buffer().clone();
        let mut t = String::new();
        for y in 0..buf.area.height {
            for x in 0..31.min(buf.area.width) {
                t.push(buf[(x, y)].symbol().chars().next().unwrap_or(' '));
            }
            t.push('\n');
        }
        t
    };
    assert!(
        watchlist_text.contains("+0.42%"),
        "watchlist 3m% rendered at its visibility width:\n{watchlist_text}"
    );

    // Render boundary B — breadth-visible wide layout renders the ETF panel
    // with enough width for its R3M column.
    let mut terminal = Terminal::new(TestBackend::new(200, 50)).unwrap();
    terminal.draw(|frame| render::draw(frame, &app)).unwrap();
    let etf_text = {
        let buf = terminal.backend().buffer().clone();
        let mut t = String::new();
        for y in 0..buf.area.height {
            let mut line = String::new();
            for x in 0..buf.area.width {
                line.push(buf[(x, y)].symbol().chars().next().unwrap_or(' '));
            }
            if line.contains("QQQ") || line.contains("3m%") || line.contains("+0.42%") {
                line.push('\n');
                t.push_str(&line);
            }
        }
        t
    };
    assert!(
        etf_text.contains("+0.42%"),
        "ETF 3m% rendered at its visibility width:\n{etf_text}\n=== FULL ===\n{}",
        {
            let mut t2 = String::new();
            let buf = terminal.backend().buffer().clone();
            for y in 0..buf.area.height {
                for x in 0..buf.area.width {
                    t2.push(buf[(x, y)].symbol().chars().next().unwrap_or(' '));
                }
                t2.push('\n');
            }
            t2
        }
    );
}

#[test]
fn r3m007_none_propagates_to_dash_never_zero() {
    let app = dual_consumer_app(None);

    // Model boundary: None stays None on both consumers.
    let row_pct = match &app.state {
        ScreenState::Loaded { model, .. } => model.rows[0].rolling_3m_pct,
        _ => panic!("loaded state expected"),
    };
    assert_eq!(row_pct, None);
    assert_eq!(
        app.etf_market
            .quotes
            .get(&sec("SPY"))
            .unwrap()
            .rolling_3m_pct,
        None
    );

    // Watchlist render boundary: dash placeholder, never a zero percentage.
    let mut terminal = Terminal::new(TestBackend::new(56, 24)).unwrap();
    terminal.draw(|frame| render::draw(frame, &app)).unwrap();
    let buf = terminal.backend().buffer().clone();
    let mut watchlist_line = String::new();
    for x in 0..buf.area.width.min(56) {
        watchlist_line.push(buf[(x, 6)].symbol().chars().next().unwrap_or(' '));
    }
    assert!(
        !watchlist_line.contains("0.00%")
            && !watchlist_line.contains("+0.")
            && !watchlist_line.contains("-0."),
        "None must not render as a zero/signed value, line: {watchlist_line:?}"
    );
}

// ──────────────────────────────────────────────
// LCOL-003 — stacked column: Watchlist → Benchmark → Breadth
// ──────────────────────────────────────────────

#[test]
fn lcol003_stacked_order_renders_top_to_bottom() {
    let app = dual_consumer_app(Some(0.42));

    let mut terminal = Terminal::new(TestBackend::new(56, 40)).unwrap();
    terminal.draw(|frame| render::draw(frame, &app)).unwrap();
    let text = buffer_text(&terminal);

    // Watchlist title above benchmark panel; breadth below benchmark.
    let wl = text.find("Watchlist");
    let bm = text.find("ETF Benchmark (1)");
    let breadth = text.find("Market Breadth");
    assert!(wl.is_some() && bm.is_some() && breadth.is_some());
    assert!(wl.unwrap() < bm.unwrap(), "watchlist above benchmark");
    // Breadth is bottom-most of the three.
    assert!(
        text.rfind("Market Breadth").unwrap() > bm.unwrap(),
        "breadth pinned to column bottom"
    );
}
