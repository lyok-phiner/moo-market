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
    assert!(text.contains("Tab    cycle focus: Watchlist → Rank → Detail"));
    assert!(text.contains("Enter  apply selected group / submit symbol"));
    assert!(text.contains("Esc    cancel picker / close help / cancel symbol input"));
    assert!(text.contains("h/?    show/hide help"));
    assert!(text.contains("/      add symbol manually"));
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
}

#[test]
fn selection_marker_is_one_dot_without_arrow() {
    assert_eq!(SELECTION_MARKER_WIDTH, 2);
    assert_eq!(format_selection_marker(true), "● ");
    assert_eq!(format_selection_marker(false), "  ");
    assert!(!format_selection_marker(true).contains('›'));
}

#[test]
fn watchlist_source_uses_high_density_default_columns() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tui/render.rs"),
    )
    .expect("render source");
    assert!(source.contains("Cell::from(\"Symbol\")"));
    assert!(source.contains("Cell::from(\"Last\")"));
    assert!(source.contains("Cell::from(\"Change%\")"));
    assert!(!source.contains("Cell::from(right("));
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
fn price_flash_uses_directional_underline_on_exact_price_span() {
    let theme = theme::theme_by_name(crate::config::ThemeName::HighContrast);
    let up = price_cell(
        theme,
        theme.negative,
        "123.45",
        Some(PriceFlashDirection::Up),
    );
    let down = price_cell(
        theme,
        theme.positive,
        "99.00",
        Some(PriceFlashDirection::Down),
    );
    assert_eq!(up.spans.len(), 1);
    assert_eq!(up.spans[0].content, "123.45");
    assert_eq!(up.spans[0].style.fg, Some(theme.negative));
    assert_eq!(up.spans[0].style.underline_color, Some(theme.positive));
    assert_eq!(down.spans[0].style.fg, Some(theme.positive));
    assert_eq!(down.spans[0].style.underline_color, Some(theme.negative));
    assert!(up.spans[0]
        .style
        .add_modifier
        .contains(Modifier::UNDERLINED));
    assert!(down.spans[0]
        .style
        .add_modifier
        .contains(Modifier::UNDERLINED));
}

#[test]
fn industry_detail_page_renders_20_gainers_and_20_losers_at_normal_geometry() {
    use crate::{
        api::{IndustryConstituentQuote, IndustryDetailResult},
        tui::app::App,
        tui::ipc::TuiIpcClient,
        tui::model::{IndustryDetailLoadState, IndustryDetailPageState, MainPanelFocus, TuiPage},
    };
    let mut gainers = Vec::new();
    let mut losers = Vec::new();
    for i in 0..25 {
        gainers.push(IndustryConstituentQuote {
            symbol: format!("G{i:02}"),
            name: format!("Gainer {i}"),
            last: 100.0 + i as f64,
            change_rate: (25 - i) as f64,
        });
        losers.push(IndustryConstituentQuote {
            symbol: format!("L{i:02}"),
            name: format!("Loser {i}"),
            last: 100.0 - i as f64,
            change_rate: -(25 - i) as f64,
        });
    }
    let (gainers20, losers20) = crate::api::classify_constituents(
        &gainers
            .iter()
            .chain(losers.iter())
            .cloned()
            .collect::<Vec<_>>(),
    );
    assert_eq!(gainers20.len(), 20);
    assert_eq!(losers20.len(), 20);
    let result = IndustryDetailResult {
        industry_code: "TEST.CODE".into(),
        industry_name: "Test Industry Name For Full Width".into(),
        change_pct: Some(3.4567),
        up_count: 20,
        down_count: 20,
        flat_count: 0,
        valid_count: 40,
        constituent_count: 40,
        top_gainers: gainers20,
        top_losers: losers20,
        constituents: Vec::new(),
        fetched_at: std::time::SystemTime::now(),
        stale: false,
    };
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    app.page = TuiPage::IndustryDetail;
    app.industry_detail = Some(IndustryDetailPageState {
        industry_code: "TEST.CODE".into(),
        industry_name: "Test Industry Name For Full Width".into(),
        load_state: IndustryDetailLoadState::Loaded(result),
        request_generation: 1,
        origin_focus: MainPanelFocus::Watchlist,
        origin_selected_code: None,
        origin_logical_index: None,
    });
    let backend = ratatui::backend::TestBackend::new(160, 60);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| crate::tui::render::draw(frame, &app))
        .unwrap();
    let buffer = terminal.backend().buffer();
    let mut full = String::new();
    for cell in buffer.content.iter() {
        full.push_str(cell.symbol());
    }
    assert!(full.contains("G19"), "20th gainer G19 should appear");
    assert!(full.contains("L19"), "20th loser L19 should appear");
    assert!(
        full.contains("Test Industry Name For Full Width"),
        "full industry name should appear"
    );
    assert!(full.contains("+3.46%"), "change should appear");
    assert!(full.contains("Last Updated"), "Last Updated should appear");
    assert!(full.contains("Esc/q Back"), "footer should appear");
}
