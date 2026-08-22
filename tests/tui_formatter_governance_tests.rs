use std::{
    fs,
    path::{Path, PathBuf},
};

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn collect_rs_files(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", dir.display()))
    {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            collect_rs_files(&path, files);
        } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
            files.push(path);
        }
    }
}

fn tui_sources_except_formatter() -> Vec<(PathBuf, String)> {
    let root = crate_root();
    let formatter = root.join("crates/moo-tui-core/src/tui/formatter.rs");
    let mut paths = Vec::new();
    collect_rs_files(&root.join("crates/moo-tui-core/src/tui"), &mut paths);
    paths
        .into_iter()
        .filter(|path| path != &formatter)
        .map(|path| {
            let source = fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
            (path, source)
        })
        .collect()
}

#[test]
fn formatter_governance_document_exists_with_required_markers() {
    let path = crate_root().join("docs/tui_formatter_governance.md");
    let source = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
    for marker in [
        "src/tui/formatter.rs",
        "format_decimal_2",
        "format_signed_decimal_2",
        "format_signed_percent",
        "Allowed local formatters",
        "Prohibited patterns",
    ] {
        assert!(
            source.contains(marker),
            "{} must contain governance marker {marker:?}",
            path.display()
        );
    }
}

#[test]
fn formatter_module_remains_private_and_shared_functions_are_crate_visible() {
    let root = crate_root();
    let module =
        fs::read_to_string(root.join("crates/moo-tui-core/src/tui/mod.rs")).expect("tui mod");
    let formatter = fs::read_to_string(root.join("crates/moo-tui-core/src/tui/formatter.rs"))
        .expect("formatter");

    assert!(module.lines().any(|line| line.trim() == "mod formatter;"));
    assert!(!module
        .lines()
        .any(|line| line.trim() == "pub mod formatter;"));
    for function in [
        "pub(crate) fn format_decimal_2",
        "pub(crate) fn format_signed_decimal_2",
        "pub(crate) fn format_signed_percent",
    ] {
        assert!(formatter.contains(function), "missing {function}");
    }
    assert!(!formatter.contains("ratatui"));
    assert!(!formatter.contains("crate::api"));
    assert!(!formatter.contains("crate::daemon"));
    assert!(!formatter.contains("crate::ipc"));
    assert!(!formatter.contains("crate::opend"));
}

#[test]
fn shared_formatter_contracts_are_not_reimplemented_outside_formatter_module() {
    let forbidden = [
        ("format!(\"{value:.2}\")", "unsigned two-decimal formatter"),
        (
            "format!(\"{price:.2}\")",
            "unsigned price two-decimal formatter",
        ),
        ("format!(\"{value:+.2}\")", "signed two-decimal formatter"),
        (
            "format!(\"{normalized:+.2}%\")",
            "signed percentage formatter",
        ),
        ("format!(\"{value:+.2}%\")", "signed percentage formatter"),
    ];

    for (path, source) in tui_sources_except_formatter() {
        for (pattern, contract) in forbidden {
            // R3M-005: presentation/rolling_3m.rs owns a DISTINCT rolling-3m
            // contract (zero renders unsigned "0.00%", non-finite renders "-"),
            // so it is not a reimplementation of format_signed_percent.
            let distinct_contract_exception = path.ends_with("render_industry_detail.rs")
                && pattern == "format!(\"{value:.2}\")"
                && matches!(
                    pattern,
                    "format!(\"{value:.2}\")" | "format!(\"{value:+.2}\")"
                )
                || (path.ends_with("presentation/rolling_3m.rs")
                    && pattern == "format!(\"{value:+.2}%\")");
            assert!(
                distinct_contract_exception || !source.contains(pattern),
                "{} reimplements {contract} with {pattern:?}; use src/tui/formatter.rs",
                path.display()
            );
        }
    }
}

#[test]
fn formatter_output_is_not_used_for_color_sorting_or_calculation() {
    for (path, source) in tui_sources_except_formatter() {
        for line in source.lines() {
            if line.contains("format_decimal_2(")
                || line.contains("format_signed_decimal_2(")
                || line.contains("format_signed_percent(")
            {
                assert!(
                    !line.contains("sort_by")
                        && !line.contains("partial_cmp")
                        && !line.contains("change_style(")
                        && !line.contains("change_color("),
                    "{} uses formatter output in prohibited logic: {line}",
                    path.display()
                );
            }
        }
    }
}
