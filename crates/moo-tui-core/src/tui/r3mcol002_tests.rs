//! R3MCOL-002 — visible Watchlist group-name row and ETF column-header row
//! removed. Data columns/semantics unchanged; reclaimed rows go to data.

use crate::tui::app::app_test_fixtures::load_result;
use crate::tui::app::App;
use crate::tui::ipc::TuiIpcClient;
use crate::tui::render;
use ratatui::{backend::TestBackend, Terminal};

fn sec(code: &str) -> moo::Security {
    moo::Security::new(moo::Market::Us, code)
}

fn new_app() -> App {
    App::new(TuiIpcClient::new("/tmp/r3mcol002-test.sock"))
}

fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
    let buf = terminal.backend().buffer().clone();
    let mut text = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            text.push(buf[(x, y)].symbol().chars().next().unwrap_or(' '));
        }
        text.push('\n');
    }
    text
}

/// Loaded watchlist with a distinctive group name and dense symbols.
fn group_app() -> App {
    let mut app = new_app();
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], Some("Tech"), true)), None);
    app
}

// ── Watchlist: visible group-name row removed ──

#[test]
fn r3mcol002_distinctive_group_name_absent_from_frame() {
    let app = group_app();
    let mut terminal = Terminal::new(TestBackend::new(56, 24)).unwrap();
    terminal.draw(|frame| render::draw(frame, &app)).unwrap();
    let text = buffer_text(&terminal);
    assert!(
        !text.contains("Tech"),
        "visible group name must be removed from the frame"
    );
}

#[test]
fn r3mcol002_first_symbol_immediately_below_top_border() {
    let app = group_app();
    let mut terminal = Terminal::new(TestBackend::new(56, 24)).unwrap();
    terminal.draw(|frame| render::draw(frame, &app)).unwrap();
    let buf = terminal.backend().buffer();

    // Row 0 = top border; row 1 must carry content (no blank or group-name
    // replacement row). The symbol may be truncated by the dense column floor.
    let first_data_row: String = (0..buf.area.width).map(|x| buf[(x, 1)].symbol()).collect();
    assert!(
        !first_data_row.trim().is_empty(),
        "first interior row must carry content"
    );
}

#[test]
fn r3mcol002_group_identity_state_preserved() {
    // Group identity/membership model state survives; only the rendered
    // group-name row was removed.
    let app = group_app();
    assert_eq!(app.visible_rows_len(), 2);
    assert_eq!(app.current_model().unwrap().rows.len(), 2);
}

// ── ETF Benchmark: header row removed, data capacity +1 ──

fn etf_app_with_members(count: usize) -> App {
    let mut app = new_app();
    app.etf_market.members = (0..count).map(|i| sec(&format!("E{i:02}"))).collect();
    for i in 0..count {
        let view = moo::SymbolView {
            symbol: sec(&format!("E{i:02}")),
            display: moo::SymbolDisplay {
                market: "US".into(),
                code: format!("E{i:02}"),
                name: Some(format!("UniqueName{i}")),
                label: format!("US.E{i:02}"),
            },
            quote: Some(moo::QuoteView {
                last_price: Some("50.00".into()),
                change_rate: Some(format!("{i}.00%")),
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
            rolling_3m_pct: Some(i as f64),
        };
        app.etf_market.apply_cached_quote(&view);
    }
    app
}

#[test]
fn r3m002_etf_header_labels_absent() {
    let app = etf_app_with_members(8);
    let mut terminal = Terminal::new(TestBackend::new(60, 20)).unwrap();
    terminal.draw(|frame| render::draw(frame, &app)).unwrap();
    let text = buffer_text(&terminal);
    assert!(
        !text.lines().any(|l| l.trim_start().starts_with("Symbol")),
        "no Symbol header label"
    );
}
