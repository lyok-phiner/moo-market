use std::fs;

#[test]
fn filter_feature_is_fully_removed() {
    for path in [
        "src/tui/app.rs",
        "src/tui/input.rs",
        "src/tui/render.rs",
        "src/tui/model_types.rs",
        "src/tui/preferences.rs",
    ] {
        let source = fs::read_to_string(path).unwrap();
        for token in [
            "filter_query",
            "filter_input",
            "BeginFilter",
            "FilterMode",
            "apply_filter",
        ] {
            assert!(
                !source.contains(token),
                "{path} contains removed token {token}"
            );
        }
    }
    assert!(!std::path::Path::new("src/tui/app_filter.rs").exists());
    assert!(!std::path::Path::new("src/tui/model_picker_filter_tests.rs").exists());
}

#[test]
fn manual_add_reuses_mutation_pipeline() {
    let manual = fs::read_to_string("src/tui/app_manual_add.rs").unwrap();
    let actions = fs::read_to_string("src/tui/app_actions.rs").unwrap();
    assert!(manual.contains("watchlist_mutation_for"));
    assert!(actions.contains("dispatch_mutation"));
    assert!(!manual.contains("send_recv"));
    assert!(!manual.contains("opend"));
}

#[test]
fn top50_renderer_has_no_rs_access_and_focus_is_visible() {
    let rank = fs::read_to_string("src/tui/render_rank.rs").unwrap();
    assert!(!rank.contains("relative_strength"));
    assert!(!rank.contains("RsWindow"));
    assert!(rank.contains("main_panel_focus"));
    assert!(rank.contains("selection_marker_style"));
}
