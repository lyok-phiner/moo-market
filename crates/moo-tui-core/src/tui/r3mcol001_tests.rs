//! R3MCOL-001 — final visible columns for Watchlist and ETF Benchmark.
//!
//! Watchlist: Symbol | Price | Change% | 3m%
//! ETF Benchmark: Symbol | Change% | 3m%   (no Last/Price, no Name)

use super::*;
use crate::tui::app::app_live::test_support::apply_live_update_for_test;
use crate::tui::app::app_test_fixtures::load_result;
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
            name: Some("UniqueName".into()),
            label: format!("US.{code}"),
        },
        quote: Some(moo::QuoteView {
            last_price: Some("123.45".into()),
            change_rate: Some("7.77%".into()),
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

/// App with SPY in the custom-group watchlist AND as an ETF member.
fn dual_app(pct: Option<f64>) -> App {
    let mut app = App::new(TuiIpcClient::new("/tmp/r3mcol-test.sock"));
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

    apply_live_update_for_test(
        &mut app,
        TuiLiveUpdate::Event(IpcEvent::SymbolViewUpdated(symbol_view("SPY", pct))),
    );
    app
}

fn draw_text(app: &App, w: u16, h: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|frame| render::draw(frame, app)).unwrap();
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

// ── Watchlist (§ Required Watchlist Tests) ──

#[test]
fn r3mcol_watchlist_renders_3m_cell_at_normal_width() {
    let app = dual_app(Some(0.42));
    let text = draw_text(&app, 56, 24); // breadth-hidden layout → watchlist inner 28
    assert!(text.contains("+0.42%"), "3m% visible at normal LCOL width");
}

#[test]
fn r3mcol_watchlist_positive_negative_zero_none_semantics() {
    for (pct, expect) in [
        (Some(1.23), "+1.23%"),
        (Some(-1.23), "-1.23%"),
        (Some(0.0), "0.00%"),
        (None, "-"),
    ] {
        let app = dual_app(pct);
        // Normal LCOL width (breadth-hidden terminal): watchlist inner 28.
        let text = draw_text(&app, 56, 24);
        assert!(
            text.contains(expect),
            "pct {pct:?} must render as {expect:?}, got:\n{text}"
        );
    }
}

#[test]
fn r3mcol_watchlist_dense_rows_still_one_apart() {
    let mut app = App::new(TuiIpcClient::new("/tmp/r3mcol-etf2.sock"));
    app.active_custom_group_members
        .extend([sec("A"), sec("B"), sec("C")]);
    let details: Vec<SelectedSymbolDetail> = ["A", "B", "C"]
        .iter()
        .map(|c| SelectedSymbolDetail {
            security: sec(c),
            symbol: c.to_string(),
            name: c.to_string(),
            snapshot: "live".into(),
            snapshot_source: "live".into(),
            last: "1".into(),
            change: "0".into(),
            change_rate: "0.00%".into(),
            open: "-".into(),
            high: "-".into(),
            low: "-".into(),
            prev_close: "-".into(),
            volume: "-".into(),
            turnover: "-".into(),
            turnover_rate: "-".into(),
            amplitude: "-".into(),
            updated_at: "-".into(),
            candles: Vec::new(),
            errors: vec![],
        })
        .collect();
    let rows: Vec<WatchlistTableRow> = ["AA1", "BB2", "CC3"]
        .iter()
        .map(|c| WatchlistTableRow {
            security: sec(c),
            symbol: c.to_string(),
            last: "1".into(),
            change: "0".into(),
            change_rate: "0.00%".into(),
            snapshot_source: "live".into(),
            min3: "-".into(),
            min15: "-".into(),
            min60: "-".into(),
            errors: "-".into(),
            live_state: LiveRowState::Live,
            rolling_3m_pct: Some(0.5),
        })
        .collect();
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

    let mut terminal = Terminal::new(TestBackend::new(56, 24)).unwrap();
    terminal.draw(|frame| render::draw(frame, &app)).unwrap();
    let buf = terminal.backend().buffer();

    // Dense rows: find each symbol's row; consecutive symbols are exactly one
    // physical row apart.
    let find_row = |needle: &str| -> Option<usize> {
        for y in 0..buf.area.height {
            let line: String = (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect();
            if line.contains(needle) {
                return Some(y as usize);
            }
        }
        None
    };
    let ya = find_row("AA1").expect("row A");
    let yb = find_row("BB2").expect("row B");
    let yc = find_row("CC3").expect("row C");
    assert_eq!(yb - ya, 1, "dense rows differ by 1");
    assert_eq!(yc - yb, 1, "dense rows differ by 1");
}

// ── ETF Benchmark exact three-column surface ──

#[test]
fn r3mcol_etf_exact_three_columns_no_last_no_name() {
    // Fixture with a unique current price and unique name so accidental
    // rendering of either is detectable.
    let mut app = App::new(TuiIpcClient::new("/tmp/r3mcol-etf.sock"));
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    app.etf_market.members = vec![sec("GTLB")];
    app.etf_market
        .apply_cached_quote(&symbol_view("GTLB", Some(0.33)));

    let text = draw_text(&app, 60, 20);

    eprintln!("ETF FRAME:\n{text}");
    eprintln!("ETF FRAME:\n{text}");
    assert!(text.contains("GTLB"), "Symbol column visible");
    // R3MCOL-002: literal column-header labels were removed; the 3m% VALUE
    // cell is the visibility proof.
    assert!(text.contains("+0.33"), "3m% value rendered with sign");

    // Last/price must NOT be rendered on the Benchmark surface.
    assert!(
        !text.contains("123.45"),
        "quote last price must not appear in Benchmark rows"
    );
    // Name must NOT be rendered.
    assert!(
        !text.contains("UniqueName"),
        "name must not appear in Benchmark rows"
    );
}

#[test]
fn r3mcol_etf_change_percent_still_rendered() {
    let mut app = App::new(TuiIpcClient::new("/tmp/r3mcol-chg.sock"));
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    app.etf_market.members = vec![sec("GTLB")];
    app.etf_market
        .apply_cached_quote(&symbol_view("GTLB", Some(0.33)));

    let text = draw_text(&app, 60, 20);
    assert!(
        text.contains("+7.77%"),
        "ETF Change% (existing canonical formatting) preserved, got:\n{text}"
    );
}

// ── Cross-surface R3M consistency ──

#[test]
fn r3mcol_same_value_both_surfaces() {
    let app = dual_app(Some(0.42));

    // Model boundary: identical numeric value on both consumers.
    let row_pct = match &app.state {
        ScreenState::Loaded { model, .. } => model.rows[0].rolling_3m_pct,
        _ => panic!("loaded state expected"),
    };
    assert_eq!(row_pct, Some(0.42));
    assert_eq!(
        app.etf_market
            .quotes
            .get(&sec("SPY"))
            .unwrap()
            .rolling_3m_pct,
        Some(0.42)
    );

    // Render boundary: identical formatted output on both surfaces.
    let wl_text = draw_text(&app, 56, 24);
    assert!(wl_text.contains("+0.42%"), "watchlist renders +0.42%");
    let etf_text = draw_text(
        &{
            let mut wide = dual_app(Some(0.42));
            wide.etf_market.members = vec![sec("SPY")];
            wide
        },
        200,
        50,
    );
    assert!(etf_text.contains("+0.42%"), "benchmark renders +0.42%");
}
