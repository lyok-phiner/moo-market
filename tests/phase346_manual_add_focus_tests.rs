use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn source(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap()
}

#[test]
fn filter_feature_is_fully_removed() {
    for path in [
        "src/tui/app.rs",
        "src/tui/input.rs",
        "src/tui/render.rs",
        "src/tui/model_types.rs",
        "src/tui/preferences.rs",
    ] {
        let source = source(path);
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
    assert!(!root().join("src/tui/app_filter.rs").exists());
    assert!(!root().join("src/tui/model_picker_filter_tests.rs").exists());
}

#[test]
fn manual_add_reuses_mutation_pipeline() {
    let manual = source("src/tui/app_manual_add.rs");
    let actions = source("src/tui/app_actions.rs");
    assert!(manual.contains("watchlist_mutation_for"));
    assert!(actions.contains("dispatch_mutation"));
    assert!(!manual.contains("send_recv"));
    assert!(!manual.contains("opend"));
}

#[test]
fn top30_renderer_has_no_rs_access_and_focus_is_visible() {
    let rank = source("src/tui/render_rank.rs");
    assert!(!rank.contains("relative_strength"));
    assert!(!rank.contains("RsWindow"));
    assert!(rank.contains("main_panel_focus"));
    assert!(rank.contains("selection_style(SelectionRole::Marker)"));
    assert!(rank.contains("BorderRole::Focused"));
}
