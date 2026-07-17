use std::{fs, path::PathBuf};

use moo::tui::theme::{active_theme, ACTIVE_PALETTE_COUNT, FABLE};
use ratatui::style::Color;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn terminal_black_palette_is_exact_and_is_the_only_active_palette() {
    assert_eq!(ACTIVE_PALETTE_COUNT, 1);
    assert_eq!(active_theme(), &FABLE);
    assert_eq!(FABLE.name, "Terminal Black");
    assert_eq!(FABLE.background, Color::Black);
    assert_eq!(FABLE.surface, Color::Black);
    assert_eq!(FABLE.popup_background, Color::Black);
    assert_eq!(FABLE.selection, Color::DarkGray);
    assert_eq!(FABLE.border, Color::DarkGray);
    assert_eq!(FABLE.header, Color::Gray);
    assert_eq!(FABLE.title, Color::White);
    assert_eq!(FABLE.primary_text, Color::Gray);
    assert_eq!(FABLE.secondary_text, Color::Gray);
    assert_eq!(FABLE.muted_text, Color::DarkGray);
    assert_eq!(FABLE.accent, Color::Cyan);
    assert_eq!(FABLE.positive, Color::LightGreen);
    assert_eq!(FABLE.negative, Color::LightRed);
    assert_eq!(FABLE.warning, Color::Yellow);
}

#[test]
fn background_border_selection_header_title_and_popup_policies_are_centralized() {
    assert_eq!(FABLE.application_style().bg, Some(Color::Black));
    assert_eq!(FABLE.surface_style().bg, Some(Color::Black));
    assert_eq!(FABLE.popup_style().bg, Some(Color::Black));
    assert_eq!(FABLE.selected_style().bg, Some(Color::DarkGray));
    assert_eq!(FABLE.border_style().fg, Some(Color::DarkGray));
    assert_eq!(FABLE.header_style().fg, Some(Color::Gray));
    assert_eq!(FABLE.header_style().bg, Some(Color::Black));
    assert_eq!(FABLE.title_style().fg, Some(Color::White));
    assert_eq!(FABLE.title_style().bg, Some(Color::Black));
    assert_eq!(FABLE.focused_border_style().fg, Some(Color::Cyan));
    assert_eq!(FABLE.change_style(Some(1.0)).fg, Some(FABLE.positive));
    assert_eq!(FABLE.change_style(Some(-1.0)).fg, Some(FABLE.negative));
    assert_eq!(FABLE.change_style(Some(0.0)).fg, Some(FABLE.secondary_text));
    assert_eq!(FABLE.change_style(None).fg, Some(FABLE.warning));
    assert_eq!(FABLE.error_style().fg, Some(FABLE.negative));
}

#[test]
fn legacy_theme_runtime_and_feature_color_literals_are_removed() {
    let production = [
        "src/tui/app.rs",
        "src/tui/app_actions.rs",
        "src/tui/app_init.rs",
        "src/tui/input.rs",
        "src/tui/render.rs",
        "src/tui/render_core_symbols.rs",
        "src/tui/render_industry_detail.rs",
        "src/tui/render_market_breadth.rs",
        "src/tui/render_rank.rs",
        "src/tui/render_selected_detail.rs",
        "src/tui/render_stock_detail.rs",
        "src/tui/render_etf_market.rs",
    ];
    for path in production {
        let source = fs::read_to_string(root().join(path)).unwrap();
        assert!(
            !source.contains("CycleTheme"),
            "legacy action remains in {path}"
        );
        assert!(
            !source.contains("ThemeName"),
            "theme selection remains in {path}"
        );
        assert!(
            !source.contains("Color::"),
            "direct product color remains in {path}"
        );
    }
    let theme = fs::read_to_string(root().join("src/tui/theme.rs")).unwrap();
    for legacy in [
        "HIGH_CONTRAST",
        "COLORBLIND_SAFE",
        "pub static CLASSIC",
        "theme_by_name",
    ] {
        assert!(
            !theme.contains(legacy),
            "legacy theme table remains: {legacy}"
        );
    }
}

#[test]
fn panels_popups_and_overlays_have_no_local_background_override() {
    let production = [
        "src/tui/render.rs",
        "src/tui/render_core_symbols.rs",
        "src/tui/render_etf_market.rs",
        "src/tui/render_industry_detail.rs",
        "src/tui/render_market_breadth.rs",
        "src/tui/render_rank.rs",
        "src/tui/render_selected_detail.rs",
        "src/tui/render_stock_detail.rs",
    ];
    for path in production {
        let source = fs::read_to_string(root().join(path)).unwrap();
        assert!(
            !source.contains(".bg("),
            "local background override remains in {path}"
        );
        assert!(
            !source.contains("Color::"),
            "local color literal remains in {path}"
        );
    }

    let render = fs::read_to_string(root().join("src/tui/render.rs")).unwrap();
    assert!(render.contains("app.theme().popup_style()"));
    assert!(render.contains("app.theme().application_style()"));
    assert!(render.contains("app.theme().header_style()"));
}

#[test]
fn fable_heat_levels_are_ordered_and_end_at_semantic_colors() {
    assert_eq!(FABLE.positive_levels[3], FABLE.positive);
    assert_eq!(FABLE.negative_levels[3], FABLE.negative);
    assert_eq!(FABLE.positive_levels.len(), 4);
    assert_eq!(FABLE.negative_levels.len(), 4);
    for pair in FABLE.positive_levels.windows(2) {
        assert_ne!(pair[0], pair[1]);
    }
    for pair in FABLE.negative_levels.windows(2) {
        assert_ne!(pair[0], pair[1]);
    }
}
