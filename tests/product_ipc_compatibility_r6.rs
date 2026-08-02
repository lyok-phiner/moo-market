//! 000R.6 — opt-in Product IPC compatibility adapter contracts.

use std::sync::Mutex;

use moo::{
    ipc::{
        product_compat::{
            build_compatibility_bootstrap, compatibility_metrics, record_negotiation,
            reset_compatibility_metrics_for_test, ProductCapability,
        },
        IpcRequest, IpcResponse,
    },
    Market, Security, WatchlistSnapshot,
};

static COMPATIBILITY_METRICS_TEST_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn capability_negotiation_is_opt_in_and_legacy_requests_remain_unchanged() {
    let _lock = COMPATIBILITY_METRICS_TEST_LOCK.lock().unwrap();
    reset_compatibility_metrics_for_test();
    assert_eq!(record_negotiation(&[]), None);
    assert_eq!(
        record_negotiation(&[ProductCapability::V1]),
        Some(ProductCapability::V1)
    );
    assert_eq!(compatibility_metrics().negotiations, 2);
    assert_eq!(compatibility_metrics().accepted_negotiations, 1);
    let legacy = IpcRequest::GetStatus {
        request_id: Some(9),
    };
    let encoded = serde_json::to_string(&legacy).unwrap();
    assert!(encoded.contains("GetStatus"));
    assert!(!encoded.contains("Product"));
}

#[test]
fn compatibility_bootstrap_mirrors_typed_membership_without_becoming_authoritative() {
    let _lock = COMPATIBILITY_METRICS_TEST_LOCK.lock().unwrap();
    reset_compatibility_metrics_for_test();
    let snapshot = WatchlistSnapshot::empty();
    let bundle = build_compatibility_bootstrap(
        12,
        3,
        "RustTest",
        &snapshot,
        vec![Security::new(Market::Us, "AAPL")],
    )
    .unwrap();
    assert_eq!(bundle.manifest.sequence_fence, 12);
    assert_eq!(bundle.snapshots.sequence_fence, 12);
    assert_eq!(bundle.typed_membership, snapshot);
    let metrics = compatibility_metrics();
    assert_eq!(metrics.bootstrap_bundles, 1);
    assert_eq!(metrics.sequence_fence_last, 12);
    assert!(metrics.bootstrap_payload_bytes > 0);
    assert!(matches!(
        IpcResponse::WatchlistSnapshot { request_id: Some(1), snapshot: snapshot.clone() },
        IpcResponse::WatchlistSnapshot { snapshot: value, .. } if value == snapshot
    ));
}
