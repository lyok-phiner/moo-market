use moo::{config::ThemeName, tui::theme};

#[test]
fn rs_text_uses_semantic_positive_negative_and_missing_styles() {
    for name in [
        ThemeName::HighContrast,
        ThemeName::Classic,
        ThemeName::ColorblindSafe,
    ] {
        let theme = theme::theme_by_name(name);
        assert_eq!(theme.change_style(Some(1.0)).fg, Some(theme.positive));
        assert_eq!(theme.change_style(Some(-1.0)).fg, Some(theme.negative));
        assert_eq!(theme.change_style(None).fg, Some(theme.pending));
    }
}

#[test]
fn selected_detail_keeps_rs_text_without_chart_renderer() {
    let detail = std::fs::read_to_string("src/tui/render_detail.rs").unwrap();
    let renderer = std::fs::read_to_string("src/tui/render.rs").unwrap();
    assert!(detail.contains("RS vs {benchmark_code}"));
    assert!(detail.contains("{value:+.2}pp"));
    assert!(!renderer.contains("render_rs_chart"));
    assert!(!renderer.contains("RS_Y_SCALE_LEVELS_PP"));
}

#[test]
fn selected_detail_uses_reclaimed_full_width() {
    let renderer = std::fs::read_to_string("src/tui/render.rs").unwrap();
    assert!(renderer.contains("frame.render_widget(detail, detail_chunks[1])"));
    assert!(!renderer.contains("Constraint::Percentage(45)"));
}
