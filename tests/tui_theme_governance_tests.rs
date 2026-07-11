use std::{fs, path::PathBuf};

use moo::{
    config::ThemeName,
    tui::theme::{theme_by_name, CLASSIC, COLORBLIND_SAFE, HIGH_CONTRAST},
};
use ratatui::style::Color;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn theme_names_and_registry_are_stable() {
    assert_eq!(
        ThemeName::parse("high_contrast").unwrap(),
        ThemeName::HighContrast
    );
    assert_eq!(ThemeName::parse("classic").unwrap(), ThemeName::Classic);
    assert_eq!(
        ThemeName::parse("colorblind_safe").unwrap(),
        ThemeName::ColorblindSafe
    );
    assert_eq!(theme_by_name(ThemeName::HighContrast), &HIGH_CONTRAST);
    assert_eq!(theme_by_name(ThemeName::Classic), &CLASSIC);
    assert_eq!(theme_by_name(ThemeName::ColorblindSafe), &COLORBLIND_SAFE);
    assert_eq!(ThemeName::HighContrast.next(), ThemeName::Classic);
    assert_eq!(ThemeName::Classic.next(), ThemeName::ColorblindSafe);
    assert_eq!(ThemeName::ColorblindSafe.next(), ThemeName::HighContrast);
}

#[test]
fn all_builtin_themes_define_every_semantic_role() {
    for theme in [&HIGH_CONTRAST, &CLASSIC, &COLORBLIND_SAFE] {
        assert_eq!(theme.symbol_style().fg, Some(theme.symbol));
        assert_eq!(theme.change_style(Some(1.0)).fg, Some(theme.positive));
        assert_eq!(theme.change_style(Some(-1.0)).fg, Some(theme.negative));
        assert_eq!(theme.change_style(Some(0.0)).fg, Some(theme.neutral));
        assert_eq!(theme.change_style(None).fg, Some(theme.pending));
        assert_eq!(theme.selection_style().fg, Some(theme.selected_fg));
        assert_eq!(theme.selection_style().bg, Some(theme.selected_bg));
    }
}

#[test]
fn tui_theme_document_lists_builtin_themes_and_roles() {
    let doc = fs::read_to_string(root().join("docs/tui-theme.md")).expect("theme document");
    for name in ["high_contrast", "classic", "colorblind_safe"] {
        assert!(doc.contains(name), "missing theme {name}");
    }
    for role in [
        "symbol",
        "positive",
        "negative",
        "neutral",
        "primary_text",
        "secondary_text",
        "pending",
        "border",
        "title",
        "selected_fg",
        "selected_bg",
        "warning",
        "error",
        "live",
        "membership",
        "detail_owner",
        "new_item",
    ] {
        assert!(doc.contains(role), "missing role {role}");
    }
}

#[test]
fn example_config_uses_valid_theme() {
    let example = fs::read_to_string(root().join("config/moo.example.toml")).unwrap();
    let config: moo::config::AppConfig = toml::from_str(&example).unwrap();
    assert_eq!(config.tui.theme, ThemeName::HighContrast);
}

#[test]
fn render_modules_use_active_theme_without_concrete_colors_or_theme_variants() {
    for entry in fs::read_dir(root().join("src/tui")).expect("tui directory") {
        let path = entry.expect("entry").path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !name.starts_with("render")
            || name.ends_with("_tests.rs")
            || name == "render_tests.rs"
            || path.extension().and_then(|ext| ext.to_str()) != Some("rs")
        {
            continue;
        }
        let source = fs::read_to_string(&path).expect("render source");
        assert!(
            !source.contains("Color::"),
            "{name} contains concrete Color"
        );
        assert!(
            !source.contains("ThemeName::"),
            "{name} selects a concrete theme"
        );
    }
    let render = fs::read_to_string(root().join("src/tui/render.rs")).unwrap();
    assert!(render.contains("app.theme()"));
    let input = fs::read_to_string(root().join("src/tui/input.rs")).unwrap();
    assert!(!input.contains("Color::"));
    let app = fs::read_to_string(root().join("src/tui/app.rs")).unwrap();
    assert!(!app.contains("std::fs::write"));
}

#[test]
fn colorblind_safe_uses_non_red_green_gain_loss_pair() {
    assert_eq!(COLORBLIND_SAFE.positive, Color::LightCyan);
    assert_eq!(COLORBLIND_SAFE.negative, Color::LightMagenta);
    assert_ne!(COLORBLIND_SAFE.positive, COLORBLIND_SAFE.negative);
}
