use moo::{
    config::ThemeName,
    tui::{relative_strength::RelativeStrengthWindows, theme},
};

#[test]
fn rs_window_text_uses_semantic_positive_negative_and_missing_styles() {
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
    let windows = RelativeStrengthWindows::default();
    assert_eq!(windows.current_pp, None);
    assert_eq!(windows.rs_1m_pp, None);
    assert_eq!(windows.rs_5m_pp, None);
    assert_eq!(windows.rs_15m_pp, None);
    assert_eq!(windows.rs_60m_pp, None);
}

#[test]
fn selected_detail_and_rs_graph_remain_absent() {
    let renderer = std::fs::read_to_string("src/tui/render.rs").unwrap();
    assert!(!renderer.contains("Selected Symbol Detail"));
    assert!(!renderer.contains("render_detail"));
    assert!(!renderer.contains("render_rs_chart"));
}

#[test]
fn full_height_two_panel_layout_is_present() {
    let renderer = std::fs::read_to_string("src/tui/render.rs").unwrap();
    assert!(renderer.contains("render_rank::render_rank_panel"));
    assert!(!renderer.contains("detail_chunks"));
}
