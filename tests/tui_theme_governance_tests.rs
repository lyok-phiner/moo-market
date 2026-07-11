use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn tui_theme_document_exists_and_lists_all_semantic_roles() {
    let doc = fs::read_to_string(root().join("docs/tui-theme.md")).expect("theme document");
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
        assert!(doc.contains(&format!("`{role}`")), "missing role {role}");
    }
    assert!(doc.contains("All new TUI components"));
    assert!(doc.contains("src/tui/theme.rs"));
}

#[test]
fn theme_code_and_document_roles_match() {
    let theme = fs::read_to_string(root().join("src/tui/theme.rs")).expect("theme code");
    let doc = fs::read_to_string(root().join("docs/tui-theme.md")).expect("theme document");
    for constant in [
        "SYMBOL",
        "POSITIVE",
        "NEGATIVE",
        "NEUTRAL",
        "PRIMARY_TEXT",
        "SECONDARY_TEXT",
        "PENDING",
        "BORDER",
        "TITLE",
        "SELECTED_FG",
        "SELECTED_BG",
        "WARNING",
        "ERROR",
        "LIVE",
        "MEMBERSHIP",
        "DETAIL_OWNER",
        "NEW_ITEM",
    ] {
        assert!(theme.contains(&format!("pub const {constant}:")));
        assert!(doc.contains(&format!("`{}`", constant.to_lowercase())));
    }
}

#[test]
fn render_modules_do_not_use_dark_red_or_define_gain_loss_colors() {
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
        assert!(!source.contains("Color::DarkRed"), "{name} uses DarkRed");
        assert!(
            !source.contains("Color::Red"),
            "{name} defines raw negative color"
        );
        assert!(
            !source.contains("Color::Green"),
            "{name} defines raw positive color"
        );
    }
}

#[test]
fn renderers_use_shared_change_and_symbol_styles() {
    let core = fs::read_to_string(root().join("src/tui/render_core_symbols.rs")).unwrap();
    let rank = fs::read_to_string(root().join("src/tui/render_rank.rs")).unwrap();
    let watch = fs::read_to_string(root().join("src/tui/render.rs")).unwrap();
    assert!(core.contains("theme::change_style_from_text"));
    assert!(rank.contains("theme::change_style"));
    assert!(core.contains("theme::symbol_style"));
    assert!(rank.contains("theme::symbol_style"));
    assert!(watch.contains("theme::symbol_style"));
}
