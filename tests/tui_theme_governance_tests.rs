use std::{fs, path::PathBuf};

use moo::tui::theme::{active_theme, ACTIVE_PALETTE_COUNT, FABLE};
use ratatui::style::Color;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn fable_palette_has_exact_approved_rgb_values_and_is_the_only_active_palette() {
    assert_eq!(ACTIVE_PALETTE_COUNT, 1);
    assert_eq!(active_theme(), &FABLE);
    assert_eq!(FABLE.name, "Fable");
    assert_eq!(FABLE.background, Color::Rgb(11, 19, 32));
    assert_eq!(FABLE.surface, Color::Rgb(17, 28, 44));
    assert_eq!(FABLE.border, Color::Rgb(41, 54, 75));
    assert_eq!(FABLE.primary_text, Color::Rgb(240, 241, 242));
    assert_eq!(FABLE.secondary_text, Color::Rgb(151, 155, 162));
    assert_eq!(FABLE.muted_text, Color::Rgb(110, 120, 135));
    assert_eq!(FABLE.accent, Color::Rgb(90, 159, 232));
    assert_eq!(FABLE.positive, Color::Rgb(56, 201, 148));
    assert_eq!(FABLE.negative, Color::Rgb(240, 107, 117));
    assert_eq!(FABLE.warning, Color::Rgb(215, 181, 109));
}

#[test]
fn semantic_roles_map_to_fable_and_selection_uses_surface() {
    assert_eq!(FABLE.application_style().bg, Some(FABLE.background));
    assert_eq!(FABLE.surface_style().bg, Some(FABLE.surface));
    assert_eq!(FABLE.selected_style().bg, Some(FABLE.surface));
    assert_eq!(FABLE.focused_border_style().fg, Some(FABLE.accent));
    assert_eq!(FABLE.title_style().fg, Some(FABLE.accent));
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
        "src/tui/render_us_industry.rs",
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
