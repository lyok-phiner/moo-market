use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn production_sources() -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_rs(&root().join("src"), &mut files);
    files
}

fn collect_rs(path: &PathBuf, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs(&path, files);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
}

#[test]
fn ownership_registry_exists_and_contains_authoritative_owner() {
    let registry = fs::read_to_string(root().join("../../design/timeline_ownership_registry.toml"))
        .expect("Timeline ownership registry must exist");
    assert!(registry.contains("authoritative_historical_baseline_normalizer"));
    assert!(registry.contains("src/timeline_normalization.rs"));
    assert!(registry.contains("src/diagnostics/services.rs"));
}

#[test]
fn exactly_one_historical_baseline_normalizer_is_registered() {
    let registry =
        fs::read_to_string(root().join("../../design/timeline_ownership_registry.toml")).unwrap();
    assert_eq!(
        registry
            .matches("authoritative_historical_baseline_normalizer")
            .count(),
        1
    );
}

#[test]
fn daemon_baseline_uses_normalizer_and_has_no_inline_point_construction() {
    let source =
        fs::read_to_string(root().join("src/daemon/service_market_data_candles.rs")).unwrap();
    assert!(source.contains("normalize_timeline_bars"));
    let baseline = source
        .split("pub(super) async fn refresh_timeline_cache_if_missing")
        .nth(1)
        .unwrap();
    assert!(!baseline.contains("TimelinePointView {"));
}

#[test]
fn legacy_reference_is_test_only() {
    assert!(!production_sources().iter().any(|path| {
        fs::read_to_string(path)
            .map(|source| {
                source.contains("LegacyTimelineOutput")
                    || source.contains("timeline_legacy_reference")
            })
            .unwrap_or(false)
    }));
}

#[test]
fn tui_does_not_define_normalization_owner() {
    for path in production_sources()
        .into_iter()
        .filter(|path| path.to_string_lossy().contains("/tui/"))
    {
        let source = fs::read_to_string(path).unwrap();
        assert!(!source.contains("normalize_timeline_bars("));
    }
}
