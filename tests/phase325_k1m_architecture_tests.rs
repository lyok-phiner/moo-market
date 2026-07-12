use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn relative_strength_path_does_not_reference_request_history_kline() {
    let source = fs::read_to_string(root().join("src/daemon/service_relative_strength_kline.rs"))
        .expect("relative strength source");
    assert!(!source.contains("request_history_kline"));
    assert!(!source.contains("refresh_candles_cache_if_missing"));
}

#[test]
fn relative_strength_path_uses_get_kline() {
    let source = fs::read_to_string(root().join("src/daemon/service_relative_strength_kline.rs"))
        .expect("relative strength source");
    assert!(source.contains("get_candles"));
    assert!(source.contains("391"));
    assert!(source.contains("ensure_kline_opend_subscription"));
}
