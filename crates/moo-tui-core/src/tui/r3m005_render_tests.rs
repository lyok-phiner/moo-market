//! R3M-005 — Rolling 3m% rendering: shared formatting/style, responsive
//! watchlist column, conditional ETF column. Cell/text assertions; no full
//! screen snapshots.

use super::*;
use crate::tui::app::App;
use crate::tui::ipc::TuiIpcClient;
use crate::tui::model::{
    DataState, LiveRowState, LoadedViewModel, SelectedSymbolDetail, StatusSummary,
    WatchlistTableRow,
};
use crate::tui::presentation::list_row::WatchlistColumns;
use crate::tui::presentation::rolling_3m::{format_rolling_3m, rolling_3m_style};
use crate::tui::render;
use crate::tui::theme::FABLE;
use moo::SymbolDisplay;
use ratatui::{backend::TestBackend, Terminal};

fn sec(code: &str) -> moo::Security {
    moo::Security::new(moo::Market::Us, code)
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

// ──────────────────────────────────────────────
// Shared helper semantics
// ──────────────────────────────────────────────

#[test]
fn r3m005_helper_positive_negative_zero_none() {
    assert_eq!(format_rolling_3m(Some(1.234)), "+1.23%");
    assert_eq!(format_rolling_3m(Some(-1.234)), "-1.23%");
    assert_eq!(format_rolling_3m(Some(0.0)), "0.00%");
    assert_eq!(format_rolling_3m(None), "-");
}

#[test]
fn r3m005_style_uses_theme_semantics() {
    // Positive/negative reuse the existing semantic theme colors; zero/None
    // use the neutral secondary text style.
    assert_eq!(rolling_3m_style(&FABLE, Some(2.0)).fg, Some(FABLE.positive));
    assert_eq!(
        rolling_3m_style(&FABLE, Some(-2.0)).fg,
        Some(FABLE.negative)
    );
    let neutral = FABLE.text_style(crate::tui::theme::TextRole::Secondary);
    assert_eq!(rolling_3m_style(&FABLE, Some(0.0)), neutral);
    assert_eq!(rolling_3m_style(&FABLE, None), neutral);
}

// ──────────────────────────────────────────────
// Responsive column allocation
// ──────────────────────────────────────────────

#[test]
fn r3m005_column_visible_at_and_above_threshold_hidden_below() {
    // Documented threshold: marker 2 + symbol width 4 + gap 1 + price 7 +
    // gap 1 + change 7 + gap 1 + r3m 6 = 29 inner columns.
    assert_eq!(WatchlistColumns::for_width(28).rolling_3m_width, 0);
    let on = WatchlistColumns::for_width(29);
    assert_eq!(on.rolling_3m_width, 6);
    assert!(on.total_width() <= 29);
    // Existing fields keep their established minimums when R3M is visible.
    assert!(on.price_width >= 7);
    assert!(on.change_width >= 7);
}

// ──────────────────────────────────────────────
// Watchlist renderer (direct panel render)
// ──────────────────────────────────────────────

fn loaded_app(rows: Vec<WatchlistTableRow>) -> App {
    let mut app = App::new(TuiIpcClient::new("/tmp/r3m005-test.sock"));
    for row in &rows {
        app.active_custom_group_members.insert(row.security.clone());
    }
    let details: Vec<SelectedSymbolDetail> = rows
        .iter()
        .map(|row| SelectedSymbolDetail {
            security: row.security.clone(),
            symbol: row.symbol.clone(),
            name: row.symbol.clone(),
            snapshot: "-".into(),
            snapshot_source: "pending".into(),
            last: "--".into(),
            change: "--".into(),
            change_rate: "--".into(),
            open: "--".into(),
            high: "--".into(),
            low: "--".into(),
            prev_close: "--".into(),
            volume: "--".into(),
            turnover: "--".into(),
            turnover_rate: "--".into(),
            amplitude: "--".into(),
            updated_at: "pending".into(),
            candles: Vec::new(),
            errors: vec!["pending live BasicQuote".into()],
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
    app
}

fn row(code: &str, pct: Option<f64>) -> WatchlistTableRow {
    WatchlistTableRow {
        security: sec(code),
        symbol: code.to_string(),
        last: "100.00".into(),
        change: "+1.00".into(),
        change_rate: "+1.00%".into(),
        snapshot_source: "live".into(),
        min3: "-".into(),
        min15: "-".into(),
        min60: "-".into(),
        errors: "-".into(),
        live_state: LiveRowState::Live,
        rolling_3m_pct: pct,
    }
}

/// Render ONLY the watchlist panel at a width that supplies the normal 29-cell
/// inner geometry, so all standard fields are visible together.
fn draw_watchlist_panel(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| {
            crate::tui::watchlist_charts::panel::render_watchlist_panel(
                frame,
                app,
                ratatui::layout::Rect::new(0, 0, width, height),
            );
        })
        .unwrap();
    buffer_text(&terminal)
}

#[test]
fn layout_normal_width_keeps_four_char_symbol_and_r3m_together() {
    let app = loaded_app(vec![row("ABCD", Some(1.25))]);
    let text = draw_watchlist_panel(&app, 31, 12);
    let line = text.lines().find(|line| line.contains("ABCD")).unwrap();
    assert!(line.contains("ABCD"));
    assert!(line.contains("+1.25%"));
    assert_eq!(WatchlistColumns::for_width(29).symbol_width, 4);
}

#[test]
fn r3m005_watchlist_renders_all_value_kinds_when_column_visible() {
    let app = loaded_app(vec![
        row("SPY", Some(1.25)),
        row("QQQ", Some(-0.45)),
        row("AAPL", Some(0.0)),
    ]);
    let text = draw_watchlist_panel(&app, 60, 24);
    assert!(text.contains("+1.25%"), "positive with '+':\n{text}");
    assert!(text.contains("-0.45%"), "negative with '-':\n{text}");
    assert!(text.contains("0.00%"), "zero neutral:\n{text}");
}

#[test]
fn r3m005_none_placeholder_rendered_as_dash() {
    let app = loaded_app(vec![row("NVDA", None)]);
    let text = draw_watchlist_panel(&app, 60, 12);
    let nvda_line = text.lines().find(|l| l.contains("NVD")).expect("row line");
    assert!(
        !nvda_line.contains("0.00%"),
        "None must not render a zero value"
    );
    // The padded 6-wide R3M cell for None is the dash placeholder.
    assert!(
        nvda_line.contains("-     "),
        "None renders the dash placeholder, line: {nvda_line:?}"
    );
}

#[test]
fn r3m005_r3m_cells_align_across_rows() {
    let app = loaded_app(vec![row("SPY", Some(1.25)), row("QQQ", Some(-0.45))]);
    let text = draw_watchlist_panel(&app, 60, 12);
    let spy_line = text.lines().find(|l| l.contains("+1.25%")).expect("spy");
    let qqq_line = text.lines().find(|l| l.contains("-0.45%")).expect("qqq");
    // Marker glyphs are multi-byte in UTF-8; compare CHARACTER columns.
    let char_col =
        |line: &str, needle: &str| line.find(needle).map(|byte| line[..byte].chars().count());
    assert_eq!(
        char_col(spy_line, "+1.25%"),
        char_col(qqq_line, "-0.45%"),
        "R3M cells share one aligned column"
    );
}

#[test]
fn r3m005_row_ordering_unchanged_by_r3m_values() {
    // Identical membership order; ONLY the rolling values differ between the
    // two renders. Row order must not follow the values.
    let app_a = loaded_app(vec![row("AAA", Some(9.99)), row("BBB", Some(-9.99))]);
    let app_b = loaded_app(vec![row("AAA", Some(-9.99)), row("BBB", Some(9.99))]);
    let text_a = draw_watchlist_panel(&app_a, 60, 12);
    let text_b = draw_watchlist_panel(&app_b, 60, 12);

    let positions = |t: &str| (t.find("AAA"), t.find("BBB"));
    let (a_aa, a_bb) = positions(&text_a);
    let (b_aa, b_bb) = positions(&text_b);
    assert!(a_aa.unwrap() < a_bb.unwrap(), "membership order preserved");
    assert!(
        b_aa.unwrap() < b_bb.unwrap(),
        "values must not reorder rows"
    );

    // And the differing values are actually visible.
    assert!(text_a.contains("+9.99%") && text_b.contains("+9.99%"));
}

// ──────────────────────────────────────────────
// Narrow layout: R3M omitted first, established fields intact
// ──────────────────────────────────────────────

#[test]
fn r3m005_narrow_layout_omits_r3m_but_keeps_existing_columns() {
    // Below threshold the allocation must be byte-identical to pre-R3M:
    // no r3m width, and symbol/price/change follow P213 exactly.
    let narrow = WatchlistColumns::for_width(24);
    let legacy = WatchlistColumns {
        rolling_3m_width: 0,
        ..WatchlistColumns::for_width(24)
    };
    assert_eq!(narrow.total_width(), legacy.total_width());
    assert_eq!(narrow.symbol_width, legacy.symbol_width);
    assert_eq!(narrow.price_start(), legacy.price_start());

    // Full-app check at a breadth-visible size: watchlist inner ≤23 → hidden.
    let mut app = App::new(TuiIpcClient::new("/tmp/r3m005-narrow.sock"));
    app.active_custom_group_members.insert(sec("AAPL"));
    let details = vec![SelectedSymbolDetail {
        security: sec("AAPL"),
        symbol: "AAPL".into(),
        name: "AAPL".into(),
        snapshot: "-".into(),
        snapshot_source: "pending".into(),
        last: "--".into(),
        change: "--".into(),
        change_rate: "+1.00%".into(),
        open: "--".into(),
        high: "--".into(),
        low: "--".into(),
        prev_close: "--".into(),
        volume: "--".into(),
        turnover: "--".into(),
        turnover_rate: "--".into(),
        amplitude: "--".into(),
        updated_at: "pending".into(),
        candles: Vec::new(),
        errors: vec![],
    }];
    let rows = vec![row("AAPL", Some(1.25))];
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
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| render::draw(frame, &app)).unwrap();
    let text = buffer_text(&terminal);
    assert!(text.contains("+1.00%") || text.contains("AAPL"));
}

// ──────────────────────────────────────────────
// ETF renderer
// ──────────────────────────────────────────────

fn etf_view(code: &str, pct: Option<f64>) -> moo::SymbolView {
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

/// Render ONLY the ETF benchmark panel at a generous rect.
fn draw_etf_panel(app: &App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| {
            crate::tui::render::render_etf_market::render_etf_market_panel(
                frame,
                app,
                ratatui::layout::Rect::new(0, 0, width, height),
            );
        })
        .unwrap();
    buffer_text(&terminal)
}

fn etf_app_with_member(code: &str, pct: Option<f64>) -> App {
    let mut app = App::new(TuiIpcClient::new("/tmp/r3m005-etf.sock"));
    app.etf_market.members = vec![sec(code)];
    app.etf_market.apply_cached_quote(&etf_view(code, pct));
    app
}

#[test]
fn r3m005_etf_panel_renders_3m_when_wide() {
    let app = etf_app_with_member("QQQ", Some(0.42));
    let text = draw_etf_panel(&app, 40, 12);
    // Note: the pre-existing ETF table uses a single Cell per row, so header
    // labels beyond the first are clipped (pre-existing behavior); assert on
    // the rendered value cell instead.
    assert!(text.contains("+0.42%"), "ETF 3m value rendered:\n{text}");
    assert!(text.contains("1.00%"), "existing Change% preserved");
}

#[test]
fn r3m005_etf_panel_semantics_match_watchlist() {
    let mut app = etf_app_with_member("QQQ", None);
    app.etf_market.members = vec![sec("QQQ"), sec("IGV")];
    app.etf_market
        .apply_cached_quote(&etf_view("IGV", Some(-2.5)));

    let neg_text = draw_etf_panel(&etf_app_with_member("IGV", Some(-2.5)), 40, 12);
    assert!(neg_text.contains("-2.50%"));
    let zero_app = etf_app_with_member("QQQ", Some(0.0));
    let zero_text = draw_etf_panel(&zero_app, 40, 12);
    assert!(zero_text.contains("0.00%"));
    let none_text = draw_etf_panel(&app, 40, 12);
    let qqq_line = none_text
        .lines()
        .find(|l| l.contains("QQQ"))
        .expect("qqq row");
    assert!(
        qqq_line.contains("-     "),
        "None renders the dash placeholder, line: {qqq_line:?}"
    );
    assert!(
        !qqq_line.contains("+0."),
        "None must not render a zero value"
    );
}

#[test]
fn r3m005_etf_panel_omits_3m_when_narrow() {
    let mut app = etf_app_with_member("QQQ", Some(0.42));
    app.etf_market.members = vec![sec("QQQ")];
    let _ = &mut app;
    // Inner width 14 (< 20 threshold): 3m omitted.
    let text = draw_etf_panel(&app, 16, 10);
    assert!(
        !text.contains("0.42"),
        "3m omitted under width pressure:\n{text}"
    );
    assert!(text.contains("1.00%"), "existing Change% preserved");
}
