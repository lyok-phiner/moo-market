//! S5 MarketDataService ownership consolidation contracts.

use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn unified_market_data_service_owns_product_registry_and_session_caches() {
    let core = fs::read_to_string(root().join("crates/moo-daemon-core/src/daemon/service_core.rs"))
        .unwrap();
    let service =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/daemon/market_data_service.rs"))
            .unwrap();
    assert!(core.contains("market_data: MarketDataService"));
    assert!(service.contains("pub(super) struct MarketDataService"));
    assert!(service.contains("CanonicalProductRegistry"));
    assert!(service.contains("CanonicalProductCache"));
    assert!(service.contains("ResidentSessionCache"));
}

#[test]
fn warm_bootstrap_uses_unified_service_and_legacy_fallback_remains_explicit() {
    let warm = fs::read_to_string(
        root().join("crates/moo-daemon-core/src/ipc/handlers_warm_bootstrap.rs"),
    )
    .unwrap();
    let tui = fs::read_to_string(root().join("crates/moo-tui-core/src/tui/app_warm_bootstrap.rs"))
        .unwrap();
    assert!(warm.contains("warm_cached_symbol_views"));
    assert!(tui.contains("legacy startup"));
    assert!(!warm.contains("request_history_kline"));
}
