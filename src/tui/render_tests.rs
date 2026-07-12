#[cfg(test)]
use super::*;
use crate::tui::{price_flash::PriceFlashDirection, theme};
use ratatui::style::Modifier;

#[test]
fn help_text_contains_controls() {
    let text = render_help_text();
    assert!(text.contains("q      quit"));
    assert!(text.contains("r      reload current group read-only"));
    assert!(text.contains("s      toggle diagnostics (hidden by default)"));
    assert!(text.contains("g      open group picker"));
    assert!(text.contains("move selection"));
    assert!(text.contains("Tab    toggle active watchlist focus"));
    assert!(text.contains("Enter  apply selected group / apply filter"));
    assert!(text.contains("Esc    cancel picker / close help / cancel filter"));
    assert!(text.contains("h/?    show/hide help"));
    assert!(text.contains("/      filter symbols"));
    assert!(text.contains("c      clear filter"));
}

#[test]
fn help_text_contains_read_only_ipc() {
    let text = render_help_text();
    assert!(text.contains("GetStatus"));
    assert!(text.contains("GetWatchlistGroups"));
    assert!(text.contains("GetWatchlistView"));
}

#[test]
fn help_text_contains_safety_boundary() {
    let text = render_help_text();
    assert!(text.contains("No direct OpenD access"));
    assert!(text.contains("daemon IPC events"));
    assert!(text.contains("BasicQuote leases"));
    assert!(text.contains("No trading"));
}

#[test]
fn help_text_contains_status_label_explanations() {
    let text = render_help_text();
    assert!(text.contains("subs     active daemon feed subscriptions"));
    assert!(text.contains("clients  connected IPC/TUI client sessions"));
    assert!(text.contains("data     ok / partial / empty / error"));
    assert!(text.contains("partial  rows are valid; some live fields unavailable/not requested"));
    assert!(text.contains("live_events / live_last_age_ms / live_max_gap_ms"));
    assert!(text.contains("is_stalled / stall_count / stall_threshold_ms"));
    assert!(text.contains("live_health tracks session state"));
    assert!(text.contains("Diagnostics are optional and hidden by default"));
}

#[test]
fn render_source_has_no_header_command_prompt_list() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tui/render.rs"),
    )
    .expect("render source");
    assert!(!source.contains(&format!("{}{}", "q quit", "  r reload")));
    assert!(!source.contains(&format!("{}{}", "s status", "  g groups")));
    assert!(!source.contains(&format!("{}{}", "/ filter", "  c clear")));
}

#[test]
fn render_source_hides_header_and_default_diagnostics() {
    let render = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tui/render.rs"),
    )
    .expect("render source");
    let helpers = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tui/render_helpers.rs"),
    )
    .unwrap_or_default();
    let source = format!("{render}\n{helpers}");
    assert!(!source.contains("title(\"Header\")"));
    assert!(source.contains("app.show_status()"));
    assert!(source.contains("title(\"Diagnostics\")"));
    assert!(source.contains("INTEGRITY_ALARM"));
}

#[test]
fn watchlist_scanner_formats_signed_change_percent() {
    assert_eq!(format_change_percent("1.234%"), "+1.23%");
    assert_eq!(format_change_percent("-1.234%"), "-1.23%");
    assert_eq!(format_change_percent("0.000%"), "0.00%");
    assert_eq!(format_change_percent("-"), "-");
    assert_eq!(right("1.23", LAST_WIDTH), "      1.23");
}

#[test]
fn watchlist_source_uses_high_density_default_columns() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tui/render.rs"),
    )
    .expect("render source");
    assert!(source.contains("Cell::from(\"Symbol\")"));
    assert!(source.contains("Cell::from(right(\"Last\""));
    assert!(source.contains("Cell::from(right(\"Change%\""));
    assert!(!source.contains("Cell::from(\"Change\")"));
    assert!(!source.contains("Cell::from(\"3m\")"));
    assert!(!source.contains("Cell::from(\"15m\")"));
    assert!(!source.contains("Cell::from(\"1h\")"));
    assert!(!source.contains("Cell::from(\"Errors\")"));
}

#[test]
fn watchlist_scanner_uses_price_colors() {
    let theme = theme::theme_by_name(crate::config::ThemeName::HighContrast);
    assert_eq!(change_color(theme, "+1.23%"), theme.positive);
    assert_eq!(change_color(theme, "-1.23%"), theme.negative);
    assert_eq!(change_color(theme, "0.00%"), theme.neutral);
}

#[test]
fn watchlist_symbol_is_visually_emphasized() {
    let theme = theme::theme_by_name(crate::config::ThemeName::HighContrast);
    let style = theme.symbol_style();
    assert_eq!(style.fg, Some(theme.symbol));
    assert!(style.add_modifier.contains(Modifier::BOLD));
}

#[test]
fn selected_direction_styles_preserve_price_direction() {
    let theme = theme::theme_by_name(crate::config::ThemeName::HighContrast);
    let positive = direction_style(theme, theme.positive);
    let negative = direction_style(theme, theme.negative);
    let neutral = direction_style(theme, theme.neutral);
    assert_eq!(positive.fg, Some(theme.positive));
    assert_eq!(negative.fg, Some(theme.negative));
    assert_eq!(neutral.fg, Some(theme.neutral));
}

#[test]
fn price_flash_styles_add_bounded_accent_without_replacing_color() {
    let theme = theme::theme_by_name(crate::config::ThemeName::HighContrast);
    let up = price_style(theme, theme.positive, Some(PriceFlashDirection::Up));
    let down = price_style(theme, theme.negative, Some(PriceFlashDirection::Down));
    assert_eq!(up.fg, Some(theme.positive));
    assert_eq!(down.fg, Some(theme.negative));
    assert!(up.add_modifier.contains(Modifier::UNDERLINED));
    assert!(down.add_modifier.contains(Modifier::ITALIC));
}

#[test]
fn detail_panel_renders_secondary_feed_summary() {
    use crate::tui::model::{SelectedSymbolDetail, TuiSecondaryFeedDetail};
    let detail = SelectedSymbolDetail {
        symbol: "US.AAPL".into(),
        name: "Apple".into(),
        snapshot: "available".into(),
        snapshot_source: "BasicQot".into(),
        last: "100.00".into(),
        change: "1.00".into(),
        change_rate: "1.00%".into(),
        open: "99.00".into(),
        high: "101.00".into(),
        low: "98.00".into(),
        prev_close: "99.00".into(),
        volume: "1000".into(),
        turnover: "100000".into(),
        turnover_rate: "0.5".into(),
        amplitude: "3.0".into(),
        updated_at: "2026-07-09".into(),
        candles: vec![],
        errors: vec![],
    };
    let feeds = TuiSecondaryFeedDetail {
        symbol: "US.AAPL".into(),
        order_book_bids: 25,
        order_book_asks: 32,
        order_book_status: "available".into(),
        ticker_items: 1,
        ticker_status: "available".into(),
        timeline_items: 0,
        timeline_status: "available".into(),
    };
    let text = render_detail::render_detail_text(
        Some(&detail),
        Some(&feeds),
        None,
        "QQQ",
        crate::tui::theme::theme_by_name(crate::config::ThemeName::HighContrast),
    );
    let text = text.to_string();
    assert!(text.contains("ob=25x32 available"));
    assert!(text.contains("ticker=1 available"));
    assert!(text.contains("timeline=0 available"));
}

#[test]
fn detail_panel_omits_secondary_feed_line_when_unloaded() {
    let text = render_detail::render_detail_text(
        None,
        None,
        None,
        "QQQ",
        crate::tui::theme::theme_by_name(crate::config::ThemeName::HighContrast),
    );
    let text = text.to_string();
    assert!(!text.contains("ob="));
    assert!(!text.contains("ticker="));
    assert!(!text.contains("timeline="));
}

#[test]
fn detail_panel_renders_partial_secondary_feed_errors() {
    use crate::tui::model::{SelectedSymbolDetail, TuiSecondaryFeedDetail};
    let detail = SelectedSymbolDetail {
        symbol: "US.AAPL".into(),
        name: "Apple".into(),
        snapshot: "available".into(),
        snapshot_source: "BasicQot".into(),
        last: "100.00".into(),
        change: "1.00".into(),
        change_rate: "1.00%".into(),
        open: "99.00".into(),
        high: "101.00".into(),
        low: "98.00".into(),
        prev_close: "99.00".into(),
        volume: "1000".into(),
        turnover: "100000".into(),
        turnover_rate: "0.5".into(),
        amplitude: "3.0".into(),
        updated_at: "2026-07-09".into(),
        candles: vec![],
        errors: vec![],
    };
    let feeds = TuiSecondaryFeedDetail {
        symbol: "US.AAPL".into(),
        order_book_bids: 0,
        order_book_asks: 0,
        order_book_status: "error: TEST".into(),
        ticker_items: 1,
        ticker_status: "available".into(),
        timeline_items: 0,
        timeline_status: "available".into(),
    };
    let text = render_detail::render_detail_text(
        Some(&detail),
        Some(&feeds),
        None,
        "QQQ",
        crate::tui::theme::theme_by_name(crate::config::ThemeName::HighContrast),
    );
    let text = text.to_string();
    assert!(text.contains("ob=0x0 error: TEST"));
    assert!(text.contains("ticker=1 available"));
    assert!(text.contains("timeline=0 available"));
}

#[test]
fn help_text_documents_detail_feed_refresh_key() {
    let text = render_help_text();
    assert!(text.contains("d      refresh selected symbol detail feeds"));
}

#[test]
fn detail_shows_signed_rs_and_qqq_benchmark() {
    use crate::tui::model::SelectedSymbolDetail;
    let detail = SelectedSymbolDetail {
        symbol: "US.AAPL".into(),
        name: "Apple".into(),
        snapshot: "live".into(),
        snapshot_source: "live".into(),
        last: "100".into(),
        change: "1".into(),
        change_rate: "1%".into(),
        open: "99".into(),
        high: "101".into(),
        low: "98".into(),
        prev_close: "99".into(),
        volume: "1".into(),
        turnover: "1".into(),
        turnover_rate: "1".into(),
        amplitude: "1".into(),
        updated_at: "now".into(),
        candles: vec![],
        errors: vec![],
    };
    let text = render_detail::render_detail_text(
        Some(&detail),
        None,
        Some(1.23),
        "QQQ",
        crate::tui::theme::theme_by_name(crate::config::ThemeName::HighContrast),
    )
    .to_string();
    assert!(text.contains("RS vs QQQ"));
    assert!(text.contains("+1.23pp"));
}

#[test]
fn detail_shows_pending_rs_when_unavailable() {
    let text = render_detail::render_detail_text(
        None,
        None,
        None,
        "QQQ",
        crate::tui::theme::theme_by_name(crate::config::ThemeName::HighContrast),
    )
    .to_string();
    assert!(text.contains("RS vs QQQ:  pending"));
}

#[test]
fn watchlist_terminal_widths_have_exact_heat_widths() {
    // At <90 columns Watchlist uses the full terminal width. At >=90 it uses 60%.
    assert_eq!(super::watchlist_heat_width(80), 36);
    assert_eq!(super::watchlist_heat_width(60), 16); // 100-column terminal: 60% panel
    assert_eq!(super::watchlist_heat_width(72), 28); // 120-column terminal: 60% panel
    assert_eq!(super::watchlist_heat_width(47), 0);
}
