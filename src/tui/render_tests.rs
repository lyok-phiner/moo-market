#[cfg(test)]
use super::*;
use crate::tui::{price_flash::PriceFlashDirection, theme};
use ratatui::style::Modifier;

#[test]
fn help_text_contains_controls() {
    let text = render_help_text();
    assert!(text.contains("q      Dashboard: quit; Industry Detail: back"));
    assert!(text.contains("r      reload current group read-only"));
    assert!(text.contains("s      toggle diagnostics (hidden by default)"));
    assert!(text.contains("g      open group picker"));
    assert!(text.contains("move selection"));
    assert!(text.contains("Industry Detail: Top Movers ↔ Constituents"));
    assert!(text.contains("Enter  selected stock: Stock Detail"));
    assert!(text.contains("Esc    cancel picker/help/input"));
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
        refresh_error: None,
        cache_hit: false,
        connection_generation: 0,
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
        detail_focus: crate::tui::model::IndustryDetailFocus::Gainers,
        selected_gainer_code: None,
        selected_gainer_index: None,
        selected_loser_code: None,
        selected_loser_index: None,
        selected_constituent_code: None,
        selected_constituent_index: None,
        constituent_scroll_offset: 0,
        is_refreshing: false,
        refresh_reason: None,
        last_refresh_started_at: None,
        last_refresh_completed_at: None,
        next_refresh_at: None,
        active_connection_generation: 0,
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

fn stock_detail_test_app(
    theme_name: crate::config::ThemeName,
    state: crate::tui::model::StockDetailLoadState,
) -> crate::tui::app::App {
    use crate::tui::{
        app::App,
        ipc::TuiIpcClient,
        model::{StockDetailOrigin, StockDetailPageState, TuiPage},
    };
    let security = crate::Security::new(crate::Market::Us, "AAPL");
    let mut app = App::with_theme(TuiIpcClient::new("/tmp/test.sock"), theme_name);
    app.page = TuiPage::StockDetail;
    app.stock_detail = Some(StockDetailPageState {
        security: security.clone(),
        display_symbol: "US.AAPL".into(),
        display_name: "Apple Inc.".into(),
        load_state: state,
        request_generation: 1,
        active_connection_generation: 0,
        origin: StockDetailOrigin::Watchlist {
            group: None,
            security,
            index: 0,
            scroll_offset: 0,
        },
    });
    app
}

fn render_app_text(app: &crate::tui::app::App, width: u16, height: u16) -> String {
    let backend = ratatui::backend::TestBackend::new(width, height);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| crate::tui::render::draw(frame, app))
        .unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}

#[test]
fn stock_detail_loading_loaded_error_and_geometry_are_safe() {
    use crate::{BasicQuote, GetSnapshotResult, GetSnapshotSource, Market, Security};
    let security = Security::new(Market::Us, "AAPL");
    let quote = BasicQuote {
        security: security.clone(),
        name: Some("Apple Inc.".into()),
        is_suspended: false,
        cur_price: 101.0,
        last_close_price: 100.0,
        open_price: 100.5,
        high_price: 102.0,
        low_price: 99.5,
        volume: 12345,
        turnover: 9999.0,
        turnover_rate: 0.1,
        amplitude: 1.0,
        update_time: Some("2026-07-15 12:00:00".into()),
        update_timestamp: Some(1.0),
    };
    for theme in [
        crate::config::ThemeName::HighContrast,
        crate::config::ThemeName::Classic,
        crate::config::ThemeName::ColorblindSafe,
    ] {
        let loading =
            stock_detail_test_app(theme, crate::tui::model::StockDetailLoadState::Loading);
        let text = render_app_text(&loading, 80, 20);
        assert!(text.contains("Apple Inc."));
        assert!(text.contains("Loading stock snapshot"));

        let loaded = stock_detail_test_app(
            theme,
            crate::tui::model::StockDetailLoadState::Loaded(Box::new(GetSnapshotResult {
                security: security.clone(),
                quote: Some(quote.clone()),
                source: GetSnapshotSource::OpenD,
            })),
        );
        for (width, height) in [(120, 30), (45, 12), (30, 8)] {
            let text = render_app_text(&loaded, width, height);
            assert!(text.contains("Stock Detail"));
            assert!(text.contains("Last"));
        }
        let text = render_app_text(&loaded, 120, 30);
        for expected in [
            "+1.00",
            "+1.00%",
            "Open",
            "High",
            "Low",
            "Prev Close",
            "12345",
            "9999.00",
            "Last Updated",
            "Esc/q Back",
        ] {
            assert!(text.contains(expected), "missing {expected}");
        }
    }
    let missing = stock_detail_test_app(
        crate::config::ThemeName::HighContrast,
        crate::tui::model::StockDetailLoadState::Loaded(Box::new(GetSnapshotResult {
            security: security.clone(),
            quote: None,
            source: GetSnapshotSource::Cache,
        })),
    );
    assert!(render_app_text(&missing, 60, 12).contains("no quote fields"));
    let error = stock_detail_test_app(
        crate::config::ThemeName::HighContrast,
        crate::tui::model::StockDetailLoadState::Error("bounded".into()),
    );
    assert!(render_app_text(&error, 60, 12).contains("Stock snapshot unavailable"));
}

fn industry_detail_test_app(
    theme_name: crate::config::ThemeName,
    constituents: Vec<crate::api::IndustryConstituentQuote>,
) -> crate::tui::app::App {
    use crate::{
        api::IndustryDetailResult,
        tui::{
            app::App,
            ipc::TuiIpcClient,
            model::{
                IndustryDetailFocus, IndustryDetailLoadState, IndustryDetailPageState,
                MainPanelFocus, TuiPage,
            },
        },
    };
    let movers = constituents.iter().take(20).cloned().collect::<Vec<_>>();
    let result = IndustryDetailResult {
        industry_code: "LIST2000".into(),
        industry_name: "Very Long Industry Name Used To Verify Safe Truncation".into(),
        change_pct: Some(1.25),
        up_count: constituents.len(),
        down_count: 0,
        flat_count: 0,
        valid_count: constituents.len(),
        constituent_count: constituents.len(),
        top_gainers: movers,
        top_losers: Vec::new(),
        constituents,
        fetched_at: std::time::SystemTime::now(),
        stale: false,
        refresh_error: None,
        cache_hit: false,
        connection_generation: 0,
    };
    let mut state = IndustryDetailPageState {
        industry_code: "LIST2000".into(),
        industry_name: "Very Long Industry Name Used To Verify Safe Truncation".into(),
        load_state: IndustryDetailLoadState::Loading,
        request_generation: 1,
        origin_focus: MainPanelFocus::Industry,
        origin_selected_code: Some("LIST2000".into()),
        origin_logical_index: Some(0),
        detail_focus: IndustryDetailFocus::Constituents,
        selected_gainer_code: None,
        selected_gainer_index: None,
        selected_loser_code: None,
        selected_loser_index: None,
        selected_constituent_code: None,
        selected_constituent_index: None,
        constituent_scroll_offset: 0,
        is_refreshing: false,
        refresh_reason: None,
        last_refresh_started_at: None,
        last_refresh_completed_at: None,
        next_refresh_at: None,
        active_connection_generation: 0,
    };
    state.replace_result(result, 10);
    let mut app = App::with_theme(TuiIpcClient::new("/tmp/test.sock"), theme_name);
    app.page = TuiPage::IndustryDetail;
    app.industry_detail = Some(state);
    app
}

fn detail_quotes(count: usize) -> Vec<crate::api::IndustryConstituentQuote> {
    (0..count)
        .map(|index| crate::api::IndustryConstituentQuote {
            symbol: format!("SYM{index:02}"),
            name: format!("Constituent {index} With An Extremely Long Company Name"),
            last: 100.0 + index as f64,
            change_rate: index as f64 / 10.0,
        })
        .collect()
}

fn render_detail(app: &crate::tui::app::App, width: u16, height: u16) -> ratatui::buffer::Buffer {
    let backend = ratatui::backend::TestBackend::new(width, height);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| crate::tui::render::draw(frame, app))
        .unwrap();
    terminal.backend().buffer().clone()
}

fn rendered_text(buffer: &ratatui::buffer::Buffer) -> String {
    buffer.content().iter().map(|cell| cell.symbol()).collect()
}

#[test]
fn constituent_table_renders_columns_selection_footer_and_first_page() {
    let app = industry_detail_test_app(crate::config::ThemeName::HighContrast, detail_quotes(40));
    let buffer = render_detail(&app, 160, 60);
    let text = rendered_text(&buffer);
    for label in [
        "Constituents",
        "Symbol",
        "Name",
        "Last",
        "Change %",
        "SYM00",
        "Tab Focus",
        "↑/↓ Move",
        "PgUp/PgDn Page",
    ] {
        assert!(text.contains(label), "missing {label:?} in {text}");
    }
    assert!(!text.contains("Extremely Long Company NameConstituent"));
    assert!(buffer
        .content()
        .iter()
        .any(|cell| cell.style().add_modifier.contains(Modifier::REVERSED)));
}

#[test]
fn constituent_middle_and_final_pages_follow_scroll_state() {
    let mut app =
        industry_detail_test_app(crate::config::ThemeName::HighContrast, detail_quotes(40));
    {
        let state = app.industry_detail.as_mut().unwrap();
        state.set_constituent_selection(Some(20), 8);
    }
    let middle = rendered_text(&render_detail(&app, 120, 42));
    assert!(middle.contains("SYM20"));
    assert!(!middle.contains("Constituent 0 With"));

    {
        let state = app.industry_detail.as_mut().unwrap();
        state.set_constituent_selection(Some(39), 8);
    }
    let final_page = rendered_text(&render_detail(&app, 120, 42));
    assert!(final_page.contains("SYM39"));
    assert!(!final_page.contains("Constituent 0 With"));
}

#[test]
fn focused_and_inactive_constituent_selection_are_distinct_and_theme_aware() {
    for theme_name in [
        crate::config::ThemeName::HighContrast,
        crate::config::ThemeName::Classic,
        crate::config::ThemeName::ColorblindSafe,
    ] {
        let mut app = industry_detail_test_app(theme_name, detail_quotes(3));
        let focused = render_detail(&app, 100, 40);
        assert!(focused
            .content()
            .iter()
            .any(|cell| cell.style().add_modifier.contains(Modifier::REVERSED)));
        let expected = app.theme().selection_marker_style().fg;
        assert!(focused
            .content()
            .iter()
            .any(|cell| cell.style().fg == expected));

        app.industry_detail.as_mut().unwrap().detail_focus =
            crate::tui::model::IndustryDetailFocus::Losers;
        let inactive = render_detail(&app, 100, 40);
        assert!(!inactive
            .content()
            .iter()
            .any(|cell| cell.style().add_modifier.contains(Modifier::REVERSED)));
        assert!(inactive
            .content()
            .iter()
            .any(|cell| cell.style().fg == expected));
    }
}

#[test]
fn constituent_missing_values_and_empty_state_use_explicit_placeholders() {
    let mut quotes = detail_quotes(1);
    quotes[0].last = f64::NAN;
    quotes[0].change_rate = f64::NAN;
    let missing = rendered_text(&render_detail(
        &industry_detail_test_app(crate::config::ThemeName::HighContrast, quotes),
        100,
        40,
    ));
    assert!(missing.matches("--").count() >= 2, "rendered={missing}");

    let empty = rendered_text(&render_detail(
        &industry_detail_test_app(crate::config::ThemeName::HighContrast, Vec::new()),
        100,
        40,
    ));
    assert!(empty.contains("No constituent securities returned for this industry"));
}

#[test]
fn detail_render_is_safe_at_short_and_narrow_geometry() {
    let app = industry_detail_test_app(crate::config::ThemeName::HighContrast, detail_quotes(30));
    for (width, height) in [(160, 60), (80, 24), (30, 10), (10, 5), (1, 1)] {
        let buffer = render_detail(&app, width, height);
        assert_eq!(buffer.area.width, width);
        assert_eq!(buffer.area.height, height);
    }
}

#[test]
fn industry_detail_refreshing_stale_and_error_metadata_render_with_data() {
    let mut app =
        industry_detail_test_app(crate::config::ThemeName::HighContrast, detail_quotes(30));
    {
        let state = app.industry_detail.as_mut().unwrap();
        state.is_refreshing = true;
        let crate::tui::model::IndustryDetailLoadState::Loaded(result) = &mut state.load_state
        else {
            panic!()
        };
        result.stale = true;
        result.refresh_error = Some("temporary refresh failure".into());
    }
    let text = rendered_text(&render_detail(&app, 160, 60));
    assert!(text.contains("Refreshing..."));
    assert!(text.contains("STALE"));
    assert!(text.contains("temporary refresh failure"));
    assert!(text.contains("Last Updated"));
    assert!(text.contains("SYM00"));
    assert!(text.contains("d Refresh"));
}

#[test]
fn stale_and_refresh_indicators_are_theme_aware_and_safe_when_narrow() {
    for theme_name in [
        crate::config::ThemeName::HighContrast,
        crate::config::ThemeName::Classic,
        crate::config::ThemeName::ColorblindSafe,
    ] {
        let mut app = industry_detail_test_app(theme_name, detail_quotes(5));
        let state = app.industry_detail.as_mut().unwrap();
        state.is_refreshing = true;
        let crate::tui::model::IndustryDetailLoadState::Loaded(result) = &mut state.load_state
        else {
            panic!()
        };
        result.stale = true;
        result.refresh_error = Some("x".repeat(300));
        let buffer = render_detail(&app, 100, 30);
        let text = rendered_text(&buffer);
        assert!(text.contains("STALE"));
        assert!(buffer
            .content()
            .iter()
            .any(|cell| cell.style().fg == app.theme().warning_style().fg));
    }
}
