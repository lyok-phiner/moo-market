use std::{fs, path::Path, path::PathBuf};

use moo::tui::theme::{active_theme, ACTIVE_PALETTE_COUNT, FABLE};
use ratatui::style::Color;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn renderer_sources() -> Vec<PathBuf> {
    fn visit(dir: &Path, sources: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, sources);
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if path.extension().and_then(|extension| extension.to_str()) == Some("rs")
                && name.starts_with("render")
                && !name.ends_with("_tests.rs")
            {
                sources.push(path);
            }
        }
    }

    let mut sources = Vec::new();
    visit(&root().join("src/tui"), &mut sources);
    sources.sort();
    sources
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
fn legacy_theme_runtime_is_removed() {
    let tui = root().join("src/tui");
    for path in renderer_sources() {
        let source = fs::read_to_string(&path).unwrap();
        assert!(
            !source.contains("CycleTheme"),
            "legacy action remains in {path:?}"
        );
        assert!(
            !source.contains("ThemeName"),
            "theme selection remains in {path:?}"
        );
    }
    for path in ["app.rs", "app_actions.rs", "app_init.rs", "input.rs"] {
        let source = fs::read_to_string(tui.join(path)).unwrap();
        assert!(
            !source.contains("CycleTheme"),
            "legacy action remains in {path}"
        );
        assert!(
            !source.contains("ThemeName"),
            "theme selection remains in {path}"
        );
    }
    let theme = fs::read_to_string(tui.join("theme.rs")).unwrap();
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
fn every_renderer_is_automatically_governed_by_theme_api_whitelist() {
    let renderers = renderer_sources();
    assert!(!renderers.is_empty(), "no renderer sources discovered");
    for path in renderers {
        let source = fs::read_to_string(&path).unwrap();
        assert!(
            !source.contains(".bg("),
            "local background override remains in {path:?}"
        );
        assert!(
            !source.contains("Color::"),
            "local semantic color remains in {path:?}"
        );
        assert!(
            !source.contains("Style::default().fg("),
            "local foreground style remains in {path:?}"
        );
        assert!(
            !source.contains("Style::new().fg("),
            "local foreground style remains in {path:?}"
        );
        assert!(
            !source.contains(".underline_color("),
            "local semantic underline color remains in {path:?}"
        );
    }
}

#[test]
fn renderer_style_entry_points_are_owned_by_theme() {
    let helpers = fs::read_to_string(root().join("src/tui/render_helpers.rs")).unwrap();
    assert!(helpers.contains("theme.price_flash_style(color, flash)"));
    assert!(helpers.contains("style.foreground_style("));
    assert!(!helpers.contains("Style::default()"));

    let breadth = fs::read_to_string(root().join("src/tui/render_market_breadth.rs")).unwrap();
    assert!(breadth.contains("theme.breadth_style(range_intensity(range), is_positive)"));

    let render = fs::read_to_string(root().join("src/tui/render.rs")).unwrap();
    assert!(render.contains("app.theme().popup_style()"));
    assert!(render.contains("app.theme().application_style()"));
    assert!(render.contains("app.theme().header_style()"));
    assert!(render.contains("app.theme().foreground_style(color)"));
}

#[test]
fn theme_rs_is_the_only_production_owner_of_color_literals() {
    fn visit(dir: &Path, offenders: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, offenders);
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if path.extension().and_then(|extension| extension.to_str()) != Some("rs")
                || name.ends_with("_tests.rs")
                || name == "theme.rs"
            {
                continue;
            }
            if fs::read_to_string(&path).unwrap().contains("Color::") {
                offenders.push(path);
            }
        }
    }

    let mut offenders = Vec::new();
    visit(&root().join("src/tui"), &mut offenders);
    assert!(
        offenders.is_empty(),
        "production color literals outside theme.rs: {offenders:?}"
    );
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
