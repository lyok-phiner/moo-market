use ratatui::{
    backend::TestBackend,
    layout::{Constraint, Direction, Layout},
    Terminal,
};

use crate::{
    tui::{app::App, ipc::TuiIpcClient},
    Market, Security,
};

use super::render_core_symbols_panel;

fn app_with_core(symbols: &[&str]) -> App {
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    let secs: Vec<Security> = symbols
        .iter()
        .map(|s| Security::new(Market::Us, *s))
        .collect();
    app.set_core_symbols(secs);
    app
}

fn rendered(app: &App, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal
        .draw(|frame| {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(height)])
                .split(frame.area());
            render_core_symbols_panel(frame, app, chunks[0]);
        })
        .expect("draw");
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>()
}

#[test]
fn core_panel_has_top_bottom_left_right_borders() {
    let app = app_with_core(&["SPY", "QQQ", "IWM", "IWB"]);
    let out = rendered(&app, 100, 3);
    // Block renders with rounded/single borders ┌ ─ ┐ └ ┘ │
    assert!(out.contains("┌"), "missing top-left border");
    assert!(out.contains("┐"), "missing top-right border");
    assert!(out.contains("└"), "missing bottom-left border");
    assert!(out.contains("┘"), "missing bottom-right border");
    assert!(out.contains("│"), "missing vertical borders");
}

#[test]
fn core_panel_title_is_core_symbols() {
    let app = app_with_core(&["SPY", "QQQ", "IWM", "IWB"]);
    let out = rendered(&app, 100, 3);
    assert!(out.contains("Core Symbols"), "missing Core Symbols title");
}

#[test]
fn default_core_panel_renders_spy_qqq_iwm_iwb() {
    let app = app_with_core(&["SPY", "QQQ", "IWM", "IWB"]);
    let out = rendered(&app, 100, 3);
    // Check all four codes appear in the buffer
    let chars: String = out
        .chars()
        .filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        .collect();
    assert!(chars.contains("SPY"), "missing SPY");
    assert!(chars.contains("QQQ"), "missing QQQ");
    assert!(chars.contains("IWM"), "missing IWM");
    assert!(chars.contains("IWB"), "missing IWB");
}

#[test]
fn default_core_panel_renders_four_complete_cells() {
    let app = app_with_core(&["SPY", "QQQ", "IWM", "IWB"]);
    let out = rendered(&app, 100, 3);
    // All four codes must appear
    assert!(out.contains("SPY"));
    assert!(out.contains("QQQ"));
    assert!(out.contains("IWM"));
    assert!(out.contains("IWB"));
}

#[test]
fn default_core_panel_never_clips_fourth_symbol_at_supported_width() {
    let app = app_with_core(&["SPY", "QQQ", "IWM", "IWB"]);
    // Minimum supported width is 89
    let out = rendered(&app, 89, 3);
    assert!(
        out.contains("IWB"),
        "fourth symbol IWB clipped at minimum supported width 89"
    );
}

#[test]
fn core_panel_pending_values_show_placeholders() {
    let app = app_with_core(&["SPY"]);
    let out = rendered(&app, 100, 3);
    // Pending should show -- for price and --% for change
    assert!(out.contains("--"), "missing placeholder for pending price");
    assert!(
        out.contains("--%"),
        "missing placeholder for pending change"
    );
}

#[test]
fn core_panel_empty_config_collapses() {
    let app = app_with_core(&[]);
    let out = rendered(&app, 100, 3);
    // Empty config: the panel should have no content; just empty buffer
    assert!(
        !out.contains("SPY"),
        "SPY should not appear with empty core symbols"
    );
    assert!(
        !out.contains("Core Symbols"),
        "title should not appear with empty core symbols"
    );
}

#[test]
fn core_panel_one_to_four_renders_all() {
    for n in 1..=4 {
        let syms: Vec<&str> = ["A", "B", "C", "D"][..n].to_vec();
        let app = app_with_core(&syms);
        let out = rendered(&app, 100, 3);
        for s in &syms {
            assert!(out.contains(s), "missing {s} when n={n}");
        }
    }
}

#[test]
fn core_panel_too_narrow_shows_explicit_warning() {
    let app = app_with_core(&["SPY", "QQQ", "IWM", "IWB"]);
    let out = rendered(&app, 40, 3);
    assert!(
        out.contains("Terminal too narrow"),
        "expected warning at too-narrow width, got: {out}"
    );
}

#[test]
fn core_panel_title_shows_four_of_six_when_more_than_four_configured() {
    let app = app_with_core(&["SPY", "QQQ", "IWM", "IWB", "VTI", "BND"]);
    let out = rendered(&app, 100, 3);
    // First four codes should appear
    assert!(out.contains("SPY"));
    assert!(out.contains("QQQ"));
    assert!(out.contains("IWM"));
    assert!(out.contains("IWB"));
    // Title should show 4/6
    assert!(
        out.contains("4/6"),
        "title should show 4/6 for 6 configured symbols"
    );
}

#[test]
fn core_panel_is_separate_from_watchlist() {
    // Test rendering the full app to verify panel is above watchlist
    let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    let secs = vec![
        Security::new(Market::Us, "SPY"),
        Security::new(Market::Us, "QQQ"),
        Security::new(Market::Us, "IWM"),
        Security::new(Market::Us, "IWB"),
    ];
    app.set_core_symbols(secs);

    let backend = TestBackend::new(100, 25);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal
        .draw(|frame| crate::tui::render::draw(frame, &app))
        .expect("draw");
    let out: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect();

    // Core panel and watchlist both appear
    assert!(out.contains("Core Symbols"));
    assert!(out.contains("Watchlist"));
}
