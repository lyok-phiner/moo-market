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
        "crates/moo-tui-core/src/tui/app.rs",
        "crates/moo-tui-core/src/tui/input.rs",
        "crates/moo-tui-core/src/tui/render.rs",
        "crates/moo-tui-core/src/tui/model_types.rs",
        "crates/moo-tui-core/src/tui/preferences.rs",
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
    assert!(!root()
        .join("crates/moo-tui-core/src/tui/app_filter.rs")
        .exists());
    assert!(!root()
        .join("crates/moo-tui-core/src/tui/model_picker_filter_tests.rs")
        .exists());
}

#[test]
fn manual_add_reuses_mutation_pipeline() {
    let manual = source("crates/moo-tui-core/src/tui/app_manual_add.rs");
    let actions = source("crates/moo-tui-core/src/tui/app_actions.rs");
    assert!(manual.contains("watchlist_mutation_for"));
    assert!(actions.contains("dispatch_mutation"));
    assert!(!manual.contains("send_recv"));
    assert!(!manual.contains("opend"));
}
