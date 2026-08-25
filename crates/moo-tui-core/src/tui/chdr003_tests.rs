//! CHDR-003 — Bold chart title Price + reuse of the canonical Watchlist
//! price-change underline (PriceFlashState via `price_flash::style`).
//!
//! Proves: Price keeps CHDR-002 directional colour, gains BOLD always (when a
//! valid price is shown) and the exact Watchlist underline when the canonical
//! PriceFlashState says the price changed; Chart Change% stays plain; slots
//! are isolated by their own bound Security; symbol switches resolve the new
//! symbol's canonical annotation.

use super::*;
use crate::tui::chart_view::ChartSlot;
use crate::tui::ipc::TuiIpcClient;
use crate::tui::price_flash::PriceFlashDirection;
use crate::tui::render;
use crate::tui::theme::{TextRole, FABLE};
use ratatui::backend::TestBackend;
use ratatui::style::Modifier;
use ratatui::Terminal;

fn sec(code: &str) -> moo::Security {
    moo::Security::new(moo::Market::Us, code)
}

fn quote(
    price: &str,
    change: &str,
    flash: Option<PriceFlashDirection>,
) -> (String, String, Option<PriceFlashDirection>) {
    (price.to_string(), change.to_string(), flash)
}

/// Build the spans for one slot title (indices: 0 label, 2 price, 4 change).
fn title_spans(
    slot: ChartSlot,
    security: Option<&moo::Security>,
    q: Option<&(String, String, Option<PriceFlashDirection>)>,
) -> Vec<ratatui::text::Span<'static>> {
    crate::tui::watchlist_charts::panel::slot_title_text(slot, security, false, q, None).spans
}

// ────────────────────────────────────────────────
// Price style: colour + BOLD + underline composition
// ────────────────────────────────────────────────

#[test]
fn positive_price_is_positive_colored_bold_not_underlined() {
    let spans = title_spans(
        ChartSlot::A,
        Some(&sec("AAA")),
        Some(&quote("111.11", "+1.11%", None)),
    );
    let price = spans[2].style;
    assert_eq!(price.fg, Some(FABLE.positive));
    assert!(price.add_modifier.contains(Modifier::BOLD));
    assert!(!price.add_modifier.contains(Modifier::UNDERLINED));
    assert_eq!(price.underline_color, None);
}
#[test]
fn negative_price_is_negative_colored_bold() {
    let spans = title_spans(
        ChartSlot::B,
        Some(&sec("BBB")),
        Some(&quote("222.22", "-2.22%", None)),
    );
    let price = spans[2].style;
    assert_eq!(price.fg, Some(FABLE.negative));
    assert!(price.add_modifier.contains(Modifier::BOLD));
}
#[test]
fn zero_price_is_neutral_and_bold() {
    let spans = title_spans(
        ChartSlot::A,
        Some(&sec("AAA")),
        Some(&quote("100.00", "0.00%", None)),
    );
    let price = spans[2].style;
    assert_eq!(price.fg, FABLE.text_style(TextRole::Secondary).fg);
    assert!(price.add_modifier.contains(Modifier::BOLD));
}
#[test]
fn underline_active_preserves_directional_color_bold_and_underline() {
    // Up flash + positive change: colour must survive the underline logic.
    let up = title_spans(
        ChartSlot::A,
        Some(&sec("AAA")),
        Some(&quote("111.11", "+1.11%", Some(PriceFlashDirection::Up))),
    )[2]
    .style;
    assert_eq!(up.fg, Some(FABLE.positive));
    assert!(up.add_modifier.contains(Modifier::BOLD));
    assert!(up.add_modifier.contains(Modifier::UNDERLINED));
    // Canonical Watchlist contract: underline colour matches the direction.
    assert_eq!(up.underline_color, Some(FABLE.positive));

    // Down flash + negative change.
    let down = title_spans(
        ChartSlot::B,
        Some(&sec("BBB")),
        Some(&quote("222.22", "-2.22%", Some(PriceFlashDirection::Down))),
    )[2]
    .style;
    assert_eq!(down.fg, Some(FABLE.negative));
    assert!(down.add_modifier.contains(Modifier::BOLD));
    assert!(down.add_modifier.contains(Modifier::UNDERLINED));
    assert_eq!(down.underline_color, Some(FABLE.negative));
}
#[test]
fn underline_inactive_preserves_color_and_bold_without_underline() {
    let spans = title_spans(
        ChartSlot::A,
        Some(&sec("AAA")),
        Some(&quote("111.11", "+1.11%", None)),
    );
    let price = spans[2].style;
    assert_eq!(price.fg, Some(FABLE.positive));
    assert!(price.add_modifier.contains(Modifier::BOLD));
    assert!(!price.add_modifier.contains(Modifier::UNDERLINED));
}
#[test]
fn change_pct_is_never_bold_or_underlined_by_price() {
    for flash in [
        None,
        Some(PriceFlashDirection::Up),
        Some(PriceFlashDirection::Down),
    ] {
        let spans = title_spans(
            ChartSlot::A,
            Some(&sec("AAA")),
            Some(&quote("111.11", "+1.11%", flash)),
        );
        let change = spans[4].style;
        assert!(change.add_modifier.is_empty(), "Change% keeps no modifiers");
        assert_eq!(change.fg, Some(FABLE.positive), "Change% colour unchanged");
    }
}
#[test]
fn unavailable_price_is_plain_not_bold_underlined() {
    // Even with an active flash, an unavailable price stays neutral and
    // unemphasized (project convention; matches Watchlist non-emphasis).
    let spans = title_spans(
        ChartSlot::A,
        Some(&sec("AAA")),
        Some(&quote("-", "+1.11%", Some(PriceFlashDirection::Up))),
    );
    let price = spans[2].style;
    assert_eq!(price.fg, FABLE.text_style(TextRole::Secondary).fg);
    assert!(price.add_modifier.is_empty());
}

// ────────────────────────────────────────────────
// Canonical lifecycle equivalence + slot isolation
// ────────────────────────────────────────────────

fn app_with_rows(symbols: &[&str]) -> App {
    let mut app = App::new(TuiIpcClient::new("/tmp/chdr003-test.sock"));
    app.apply_load_result(
        Ok(crate::tui::app::app_test_fixtures::load_result(
            symbols, None, true,
        )),
        None,
    );
    // Load fixture leaves details empty; populate canonical details so the
    // live SymbolViewUpdated path can resolve the display-code row, and open
    // the membership gate (test-only mirror of production startup wiring).
    if let ScreenState::Loaded { model, .. } = &mut app.state {
        model.details = symbols
            .iter()
            .map(|code| {
                let security = sec(code);
                crate::tui::model::SelectedSymbolDetail {
                    security: security.clone(),
                    symbol: (*code).into(),
                    name: (*code).into(),
                    snapshot: "live".into(),
                    snapshot_source: "live".into(),
                    last: "100.00".into(),
                    change: "+1.01".into(),
                    change_rate: "+1.01%".into(),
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
                }
            })
            .collect();
    }
    for code in symbols {
        app.active_custom_group_members.insert(sec(code));
    }
    app.chart_view
        .set_security_for(ChartSlot::A, sec(symbols[0]));
    if symbols.len() > 1 {
        app.chart_view
            .set_security_for(ChartSlot::B, sec(symbols[1]));
    }
    app
}

fn view_for(code: &str, last: &str, change_rate: &str) -> moo::SymbolView {
    moo::SymbolView {
        symbol: sec(code),
        display: moo::SymbolDisplay {
            market: "US".into(),
            code: code.into(),
            name: None,
            label: format!("US.{code}"),
        },
        quote: Some(moo::QuoteView {
            last_price: Some(last.into()),
            open_price: None,
            high_price: None,
            low_price: None,
            prev_close_price: None,
            volume: None,
            turnover: None,
            change: Some(change_rate.into()),
            change_rate: Some(change_rate.into()),
            update_time: None,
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
        rolling_3m_pct: None,
    }
}

fn apply_quote(app: &mut App, code: &str, last: &str, change_rate: &str) -> bool {
    crate::tui::app::app_live::test_support::apply_live_update_for_test(
        app,
        crate::tui::ipc::TuiLiveUpdate::Event(moo::IpcEvent::SymbolViewUpdated(view_for(
            code,
            last,
            change_rate,
        ))),
    )
}

fn draw(app: &App, w: u16, h: u16) -> (Terminal<TestBackend>, String) {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|frame| render::draw(frame, app)).unwrap();
    let text = {
        let buf = terminal.backend().buffer().clone();
        let mut text = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                text.push(buf[(x, y)].symbol().chars().next().unwrap_or(' '));
            }
            text.push('\n');
        }
        text
    };
    (terminal, text)
}

/// Is every cell of `needle` at (row, char-col) underlined in the buffer?
fn underlined_at(terminal: &Terminal<TestBackend>, needle: &str, row: usize, col: usize) -> bool {
    let buf = terminal.backend().buffer().clone();
    let count = needle.chars().count();
    (0..count).all(|dx| {
        buf[((col + dx) as u16, row as u16)]
            .style()
            .add_modifier
            .contains(Modifier::UNDERLINED)
    })
}

/// Is every cell of `needle` at (row, char-col) bold in the buffer?
fn bold_at(terminal: &Terminal<TestBackend>, needle: &str, row: usize, col: usize) -> bool {
    let buf = terminal.backend().buffer().clone();
    let count = needle.chars().count();
    (0..count).all(|dx| {
        buf[((col + dx) as u16, row as u16)]
            .style()
            .add_modifier
            .contains(Modifier::BOLD)
    })
}

fn char_col(text: &str, needle: &str, row: usize) -> Option<usize> {
    text.lines()
        .nth(row)
        .and_then(|line| line.find(needle).map(|byte| line[..byte].chars().count()))
}

/// Char column of the first `needle` occurrence on `row` after `anchor`.
/// The Watchlist row and the chart-slot title share one buffer line; anchor on
/// the title symbol (`US.AAA`) to reach the slot title price, not the row price.
fn char_col_after(text: &str, anchor: &str, needle: &str, row: usize) -> Option<usize> {
    let line = text.lines().nth(row)?;
    let anchor_byte = line.find(anchor)?;
    let byte = line[anchor_byte..].find(needle)?;
    let full = anchor_byte + byte;
    Some(line[..full].chars().count())
}
#[test]
fn watchlist_and_title_share_underline_state_and_clear_together() {
    let mut app = app_with_rows(&["AAA", "BBB"]);
    // Load result rows start at 100.00/+1.01% (no flash). A real uptick:
    // 100.00 → 101.00 records the canonical Up flash for display code "AAA".
    assert!(apply_quote(&mut app, "AAA", "101.00", "1.00"));

    let (term, text) = draw(&app, 120, 30);
    let title_row = text
        .lines()
        .position(|l| l.contains("US.AAA"))
        .expect("slot A title row");
    let title_col =
        char_col_after(&text, "US.AAA", "101.00", title_row).expect("title price visible");
    let wl_row = text
        .lines()
        .position(|l| l.contains("AAA") && l.contains("101.00"))
        .expect("watchlist row price visible");
    let wl_col = char_col(&text, "101.00", wl_row).expect("watchlist price visible");
    // Same canonical PriceFlashState underlines Watchlist Price and Slot title.
    assert!(
        underlined_at(&term, "101.00", wl_row, wl_col),
        "Watchlist Price underlined"
    );
    assert!(
        underlined_at(&term, "101.00", title_row, title_col),
        "Slot title Price underlined"
    );
    assert!(
        bold_at(&term, "101.00", title_row, title_col),
        "Slot title Price Bold"
    );
    assert!(
        !bold_at(&term, "101.00", wl_row, wl_col),
        "Watchlist Price not Bold"
    );

    // Canonical clear: a row update where the price is unchanged (only the
    // change_rate moves) records an equal-price change → flash removed.
    apply_quote(&mut app, "AAA", "101.00", "2.00");
    let (term2, _) = draw(&app, 120, 30);
    assert!(
        !underlined_at(&term2, "101.00", title_row, title_col),
        "title underline clears on the same canonical lifecycle"
    );
    assert!(
        bold_at(&term2, "101.00", title_row, title_col),
        "Bold persists with a valid price"
    );
}
#[test]
fn slot_a_flash_does_not_affect_slot_b() {
    let mut app = app_with_rows(&["AAA", "BBB"]);
    // Only A changes (100.00 → 101.00 → Up flash); B stays at its 100.00
    // baseline with no flash.
    assert!(apply_quote(&mut app, "AAA", "101.00", "1.00"));
    let (term, text) = draw(&app, 120, 30);

    let a_row = text.lines().position(|l| l.contains("US.AAA")).unwrap();
    let b_row = text.lines().position(|l| l.contains("US.BBB")).unwrap();
    let a_col = char_col(&text, "101.00", a_row).unwrap();
    let b_col = char_col(&text, "100.00", b_row).unwrap();
    assert!(underlined_at(&term, "101.00", a_row, a_col), "A underlined");
    assert!(
        !underlined_at(&term, "100.00", b_row, b_col),
        "B not underlined"
    );
}
#[test]
fn symbol_switch_cannot_leak_old_underline() {
    let mut app = app_with_rows(&["AAA", "BBB", "DDD"]);
    // AAA flashes Up; DDD keeps its baseline (100.00) with no flash.
    assert!(apply_quote(&mut app, "AAA", "101.00", "1.00"));

    // Slot A switches AAA → DDD (canonical set_security_for path).
    app.chart_view.set_security_for(ChartSlot::A, sec("DDD"));
    let (term, text) = draw(&app, 120, 30);
    let d_row = text.lines().position(|l| l.contains("US.DDD")).unwrap();
    let d_col = char_col_after(&text, "US.DDD", "100.00", d_row).unwrap();
    assert!(
        !underlined_at(&term, "100.00", d_row, d_col),
        "AAA's active flash must not leak onto DDD"
    );
    assert!(
        bold_at(&term, "100.00", d_row, d_col),
        "valid Price stays Bold"
    );
}
#[test]
fn wsb_switch_resolves_new_symbols_canonical_annotation() {
    let mut app = app_with_rows(&["AAA", "BBB", "CCC"]);
    // CCC flashes Up; AAA/BBB stay at baseline without flash.
    assert!(apply_quote(&mut app, "CCC", "301.00", "3.00"));

    // WSB-001: Watchlist Enter binds selected CCC → Slot B.
    app.watchlist_context.move_active_to(2, 3);
    app.apply(crate::tui::input::Action::Enter);

    let (term, text) = draw(&app, 120, 30);
    let c_row = text.lines().position(|l| l.contains("US.CCC")).unwrap();
    let c_col = char_col_after(&text, "US.CCC", "301.00", c_row).expect("CCC price visible");
    assert!(
        underlined_at(&term, "301.00", c_row, c_col),
        "B=CCC resolves CCC's active canonical annotation"
    );
    assert!(bold_at(&term, "301.00", c_row, c_col));
    // Slot A untouched and not underlined (AAA had no price change).
    let a_row = text.lines().position(|l| l.contains("US.AAA")).unwrap();
    let a_col = char_col_after(&text, "US.AAA", "100.00", a_row).unwrap();
    assert!(
        !underlined_at(&term, "100.00", a_row, a_col),
        "A not underlined"
    );
}
#[test]
fn price_text_stays_realtime_and_directional_colors_unchanged() {
    let mut app = app_with_rows(&["AAA"]);
    assert!(apply_quote(&mut app, "AAA", "111.00", "1.00"));
    let (term, text) = draw(&app, 120, 30);
    let row = text.lines().position(|l| l.contains("US.AAA")).unwrap();
    let col = char_col_after(&text, "US.AAA", "111.00", row).unwrap();
    let buf = term.backend().buffer().clone();
    assert_eq!(
        buf[(col as u16, row as u16)].symbol(),
        "1",
        "price text rendered"
    );
    assert_eq!(
        buf[(col as u16, row as u16)].style().fg,
        Some(FABLE.positive),
        "positive change → positive colour (CHDR-002)"
    );

    assert!(apply_quote(&mut app, "AAA", "110.00", "-1.50"));
    let (term2, text2) = draw(&app, 120, 30);
    let row2 = text2.lines().position(|l| l.contains("US.AAA")).unwrap();
    let col2 = char_col_after(&text2, "US.AAA", "110.00", row2).unwrap();
    let buf2 = term2.backend().buffer().clone();
    assert_eq!(
        buf2[(col2 as u16, row2 as u16)].style().fg,
        Some(FABLE.negative),
        "negative change → negative colour (CHDR-002)"
    );
}
