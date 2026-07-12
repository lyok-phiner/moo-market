use moo::{
    config::ThemeName,
    tui::{
        relative_strength::{rs_braille::BrailleCell, rs_scale::RS_Y_SCALE_LEVELS_PP},
        theme,
    },
};

#[test]
fn braille_glyphs_are_single_width_codepoints() {
    let mut cell = BrailleCell::default();
    cell.set_minute_dot(0);
    cell.set_minute_dot(3);
    assert_eq!(cell.to_char().to_string().chars().count(), 1);
}

#[test]
fn themes_supply_distinct_semantic_chart_colors() {
    for name in [
        ThemeName::HighContrast,
        ThemeName::Classic,
        ThemeName::ColorblindSafe,
    ] {
        let theme = theme::theme_by_name(name);
        assert_ne!(theme.positive_style().fg, theme.negative_style().fg);
        assert!(theme.secondary_text_style().fg.is_some());
    }
}

#[test]
fn chart_uses_fixed_symmetric_scale_levels() {
    assert_eq!(RS_Y_SCALE_LEVELS_PP, &[0.5, 1.0, 2.0, 3.0, 5.0, 8.0, 12.0]);
}

#[test]
fn renderer_uses_precomputed_chart_model() {
    let source = std::fs::read_to_string("src/tui/render_rs_chart.rs").unwrap();
    assert!(source.contains("build_chart"));
    assert!(!source.contains("0x2800"));
    assert!(!source.contains("RS_Y_SCALE_LEVELS_PP"));
}
