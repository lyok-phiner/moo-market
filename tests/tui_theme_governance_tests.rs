use std::{fs, path::Path, path::PathBuf};

use moo_tui_core::tui::theme::{
    active_theme, BorderRole, SelectionRole, StatusRole, SurfaceRole, TextRole,
    ACTIVE_PALETTE_COUNT, FABLE,
};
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
    visit(&root().join("crates/moo-tui-core/src/tui"), &mut sources);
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
    assert_eq!(
        FABLE.surface_style(SurfaceRole::Application).bg,
        Some(Color::Black)
    );
    assert_eq!(
        FABLE.surface_style(SurfaceRole::Panel).bg,
        Some(Color::Black)
    );
    assert_eq!(
        FABLE.surface_style(SurfaceRole::Popup).bg,
        Some(Color::Black)
    );
    assert_eq!(
        FABLE.selection_style(SelectionRole::Row).bg,
        Some(Color::DarkGray)
    );
    assert_eq!(
        FABLE.border_style(BorderRole::Normal).fg,
        Some(Color::DarkGray)
    );
    assert_eq!(FABLE.text_style(TextRole::Header).fg, Some(Color::Gray));
    assert_eq!(FABLE.text_style(TextRole::Header).bg, Some(Color::Black));
    assert_eq!(FABLE.text_style(TextRole::Title).fg, Some(Color::White));
    assert_eq!(FABLE.text_style(TextRole::Title).bg, Some(Color::Black));
    assert_eq!(
        FABLE.border_style(BorderRole::Focused).fg,
        Some(Color::Cyan)
    );
    assert_eq!(FABLE.change_style(Some(1.0)).fg, Some(FABLE.positive));
    assert_eq!(FABLE.change_style(Some(-1.0)).fg, Some(FABLE.negative));
    assert_eq!(FABLE.change_style(Some(0.0)).fg, Some(FABLE.secondary_text));
    assert_eq!(FABLE.change_style(None).fg, Some(FABLE.warning));
    assert_eq!(
        FABLE.status_style(StatusRole::Error).fg,
        Some(FABLE.negative)
    );
}

#[test]
fn legacy_theme_runtime_is_removed() {
    let tui = root().join("crates/moo-tui-core/src/tui");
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
        assert!(
            !source.contains(".fg("),
            "renderer bypasses layered Theme API in {path:?}"
        );
    }
}

#[test]
fn renderer_style_entry_points_are_owned_by_theme() {
    // v0.0.6: render_helpers.rs no longer hosts style entry points; the shared
    // seam is presentation/market_text.rs on top of TuiTheme constructors.
    let market_text =
        fs::read_to_string(root().join("crates/moo-tui-core/src/tui/presentation/market_text.rs"))
            .unwrap();
    assert!(market_text.contains("theme.change_style_from_text"));
    assert!(market_text.contains("theme.text_style(TextRole::"));
    assert!(!market_text.contains("Style::default()"));

    let breadth =
        fs::read_to_string(root().join("crates/moo-tui-core/src/tui/render_market_breadth.rs"))
            .unwrap();
    assert!(breadth.contains("theme.breadth_style(range_signed_magnitude(range))"));

    let render = fs::read_to_string(root().join("crates/moo-tui-core/src/tui/render.rs")).unwrap();
    assert!(render.contains("surface_style(SurfaceRole::Popup)"));
    assert!(render.contains("surface_style(SurfaceRole::Application)"));
    assert!(render.contains("surface_style(SurfaceRole::Panel)"));
    let core_symbols =
        fs::read_to_string(root().join("crates/moo-tui-core/src/tui/render_core_symbols.rs"))
            .unwrap();
    assert!(core_symbols.contains("change_style_from_text"));
}

#[test]
fn reusable_component_styles_are_standardized() {
    let components =
        fs::read_to_string(root().join("crates/moo-tui-core/src/tui/components.rs")).unwrap();
    for component in [
        "pub(crate) fn panel_block",
        "pub(crate) fn popup_block",
        "pub(crate) fn bordered_block",
        "pub(crate) fn table_header",
        "pub(crate) fn titled_block",
    ] {
        assert!(
            components.contains(component),
            "missing standard component: {component}"
        );
    }

    let renderers = renderer_sources();
    for path in renderers {
        let source = fs::read_to_string(&path).unwrap();
        assert!(
            !source.contains("text_style(TextRole::Header)"),
            "renderer builds a table header instead of using table_header in {path:?}"
        );
        assert!(
            !source.contains("Block::default().borders(Borders::ALL)"),
            "renderer builds a standard border instead of using bordered_block in {path:?}"
        );
        assert!(
            !source.contains(".borders(Borders::BOTTOM)"),
            "renderer builds a standard divider instead of using a component helper in {path:?}"
        );
    }

    let render = fs::read_to_string(root().join("crates/moo-tui-core/src/tui/render.rs")).unwrap();
    assert!(render.contains("popup_block(app.theme(), \"Add Symbol\")"));
    assert!(render.contains("popup_block(app.theme(), \"Help / Controls\")"));
    // v0.0.6: the group picker popup lives in its own renderer module.
    let group_picker =
        fs::read_to_string(root().join("crates/moo-tui-core/src/tui/render_group_picker.rs"))
            .unwrap();
    assert!(
        group_picker.contains("\"Watchlist Group\""),
        "group picker keeps its themed popup"
    );
}

#[test]
fn public_theme_api_is_layered_and_has_no_legacy_duplicate_style_methods() {
    let theme = fs::read_to_string(root().join("crates/moo-tui-core/src/tui/theme.rs")).unwrap();
    for layer in [
        "pub enum SurfaceRole",
        "pub enum TextRole",
        "pub enum StatusRole",
        "pub enum SelectionRole",
        "pub enum BorderRole",
        "pub fn surface_style(&self, role: SurfaceRole)",
        "pub fn text_style(&self, role: TextRole)",
        "pub fn status_style(&self, role: StatusRole)",
        "pub fn selection_style(&self, role: SelectionRole)",
        "pub fn border_style(&self, role: BorderRole)",
    ] {
        assert!(theme.contains(layer), "missing layered Theme API: {layer}");
    }
    for duplicate in [
        "pub fn application_style",
        "pub fn popup_style",
        "pub fn selected_style",
        "pub fn header_style",
        "pub fn symbol_style",
        "pub fn primary_text_style",
        "pub fn secondary_text_style",
        "pub fn muted_text_style",
        "pub fn positive_style",
        "pub fn negative_style",
        "pub fn pending_style",
        "pub fn focused_border_style",
        "pub fn title_style",
        "pub fn selection_marker_style",
        "pub fn warning_style",
        "pub fn error_style",
        "pub fn live_style",
        "pub fn new_item_style",
        "pub fn foreground_style",
        "pub fn breadth_level_color",
    ] {
        assert!(
            !theme.contains(duplicate),
            "duplicate Theme API remains: {duplicate}"
        );
    }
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
            let source = fs::read_to_string(&path).unwrap();
            // v0.0.6 allowances (both verified non-owning):
            // - candle_pixel_renderer.rs only *converts* ratatui theme colors to
            //   RGBA for the kitty pixel transport (CHDR-002); it defines no
            //   palette of its own.
            // - presentation/rolling_3m.rs touches `Color::` exclusively inside
            //   its #[cfg(test)] assertions.
            if path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n == "candle_pixel_renderer.rs")
            {
                continue;
            }
            let production_source = source
                .split("#[cfg(test)]")
                .next()
                .unwrap_or(&source)
                .to_string();
            if production_source.contains("Color::") {
                offenders.push(path);
            }
        }
    }

    let mut offenders = Vec::new();
    visit(&root().join("crates/moo-tui-core/src/tui"), &mut offenders);
    assert!(
        offenders.is_empty(),
        "production color literals outside theme.rs: {offenders:?}"
    );
}

#[test]
fn fable_breadth_gradient_has_neutral_and_directional_endpoints() {
    assert_eq!(
        FABLE.breadth_neutral,
        ratatui::style::Color::Rgb(238, 240, 242)
    );
    assert_eq!(
        FABLE.breadth_positive,
        ratatui::style::Color::Rgb(0, 132, 78)
    );
    assert_eq!(
        FABLE.breadth_negative,
        ratatui::style::Color::Rgb(196, 44, 62)
    );
    assert_eq!(
        FABLE.breadth_style(Some(0.0)).fg,
        Some(FABLE.breadth_neutral)
    );
    assert_eq!(
        FABLE.breadth_style(Some(10.0)).fg,
        Some(FABLE.breadth_positive)
    );
    assert_eq!(
        FABLE.breadth_style(Some(-10.0)).fg,
        Some(FABLE.breadth_negative)
    );
    assert_ne!(
        FABLE.breadth_style(Some(1.0)),
        FABLE.breadth_style(Some(1.1))
    );
}
