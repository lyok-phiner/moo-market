//! Category: Architecture + Boundary.

use std::{collections::BTreeSet, fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn request_names() -> BTreeSet<String> {
    let registry = fs::read_to_string(root().join("docs/ipc_contract_registry.toml")).unwrap();
    let mut names = BTreeSet::new();
    let mut in_requests = false;
    for line in registry.lines().map(str::trim) {
        if line.starts_with("[[") {
            in_requests = line == "[[requests]]";
        } else if in_requests {
            if let Some(value) = line.strip_prefix("name = \"") {
                names.insert(value.trim_end_matches('"').to_string());
            }
        }
    }
    names
}

fn routed_variants(source: &str) -> BTreeSet<String> {
    let mut variants = BTreeSet::new();
    let marker = "IpcRequest::";
    let mut remainder = source;
    while let Some(index) = remainder.find(marker) {
        remainder = &remainder[index + marker.len()..];
        let name = remainder
            .split(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
            .next()
            .unwrap();
        variants.insert(name.to_string());
    }
    variants
}

#[test]
fn exhaustive_dispatch_still_covers_all_v1_requests() {
    let mut actual = BTreeSet::new();
    for file in [
        "handlers.rs",
        "handlers_feed_views.rs",
        "handlers_subscriptions.rs",
    ] {
        actual.extend(routed_variants(
            &fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc").join(file)).unwrap(),
        ));
    }
    let expected = request_names();
    // S7 adds a second capability-gated resident snapshot request while every
    // legacy v1 request remains in the same exhaustive dispatch set.
    assert_eq!(expected.len(), 46);
    assert_eq!(actual, expected);
    let dispatcher =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/handlers.rs")).unwrap();
    assert!(dispatcher.contains("match request"));
    assert!(
        !dispatcher.contains("_ =>"),
        "dispatcher must remain exhaustive"
    );
}

#[test]
fn request_families_are_routed_to_named_private_adapters() {
    let ipc_mod = fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/mod.rs")).unwrap();
    for module in [
        "handlers_feed_views",
        "handlers_subscriptions",
        "handlers_response",
    ] {
        assert!(ipc_mod.contains(&format!("mod {module};")));
        assert!(!ipc_mod.contains(&format!("pub mod {module};")));
    }
    let dispatcher =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/handlers.rs")).unwrap();
    assert!(dispatcher.contains("handle_feed_view_request(outbound, service, request)"));
    assert!(dispatcher.contains("handle_subscription_request("));
    assert!(dispatcher.lines().count() <= 280);
}

#[test]
fn feed_view_adapter_preserves_request_id_response_and_call_mapping() {
    let source =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/handlers_feed_views.rs"))
            .unwrap();
    for markers in [
        [
            "GetOrderBookView",
            "OrderBookView",
            "service.order_book_view(symbol).await",
        ],
        [
            "GetTickerView",
            "TickerView",
            "service.ticker_view(symbol, limit).await",
        ],
        [
            "GetCandlesView",
            "CandlesView",
            "service.candles_view(symbol, period, limit).await",
        ],
        [
            "GetTimelineView",
            "TimelineView",
            "service.timeline_view(symbol).await",
        ],
        [
            "GetMarketDataView",
            "MarketDataViewResult",
            "service.get_market_data_view(symbols, periods).await",
        ],
    ] {
        for marker in markers {
            assert!(source.contains(marker), "feed adapter missing {marker}");
        }
    }
    assert!(source.matches("request_id").count() >= 10);
}

#[test]
fn subscription_adapter_preserves_ack_error_interest_and_lease_semantics() {
    let source =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/handlers_subscriptions.rs"))
            .unwrap();
    for marker in [
        "FeedLeaseOwner::session(subscriber_id)",
        "ensure_symbol_feeds_for",
        "release_symbol_feeds_for",
        "SymbolFeedsAck",
        "SymbolViewError",
        "add_interests_for_subscriber",
        "record_interests(interests, &securities, &sub_types).await",
        "SubscribeAck",
        "SubscribeError",
        "unsubscribe_interests(",
        "UnsubscribeAck",
        "UnsubscribeError",
        "service.get_snapshot(securities).await",
        "GetSnapshotResult",
        "GetSnapshotError",
    ] {
        assert!(
            source.contains(marker),
            "subscription adapter missing {marker}"
        );
    }
    assert!(!source.contains("crate::opend"));
    assert!(!source.contains("crate::proto"));
}

#[test]
fn stable_outbound_error_mapping_has_one_owned_helper() {
    let helper =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/handlers_response.rs"))
            .unwrap();
    assert!(helper.contains("outbound channel closed"));
    assert!(helper.contains("MooError::Internal"));
    assert!(helper.contains("closed_outbound_channel_keeps_stable_internal_error"));
    for file in [
        "handlers.rs",
        "handlers_feed_views.rs",
        "handlers_subscriptions.rs",
    ] {
        let source =
            fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc").join(file)).unwrap();
        assert!(
            !source.contains("outbound channel closed"),
            "duplicate error mapping in {file}"
        );
    }
}

#[test]
fn contract_runtime_framing_and_event_backpressure_boundaries_are_unchanged() {
    let message = fs::read_to_string(root().join("src/ipc/message.rs")).unwrap();
    let frame = fs::read_to_string(root().join("src/ipc/frame.rs")).unwrap();
    let session =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/session.rs")).unwrap();
    assert!(message.contains("pub enum IpcRequest"));
    assert!(frame.contains("DEFAULT_MAX_FRAME_LEN"));
    assert!(session.contains("RecvError::Lagged(skipped)"));
    assert!(session
        .contains("handle_request(outbound, codec, service, subscriber_id, interests, request)"));
    for adapter in [
        "handlers_feed_views.rs",
        "handlers_subscriptions.rs",
        "handlers_response.rs",
    ] {
        let source =
            fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc").join(adapter))
                .unwrap();
        assert!(!source.contains("serde::Serialize"));
        assert!(!source.contains("read_framed_message"));
        assert!(!source.contains("write_framed_message"));
        assert!(!source.contains("broadcast::"));
    }
}

#[test]
fn phase_025_updates_modularity_and_roadmap_completion() {
    let modularity =
        fs::read_to_string(root().join("docs/architecture_modularity_registry.toml")).unwrap();
    for marker in [
        "[phase_025_after]",
        "oversized_production_files = 16",
        "path = \"crates/moo-daemon-core/src/ipc/handlers.rs\"",
        "request_variants_before = 36",
        "request_variants_after = 36",
    ] {
        assert!(
            modularity.contains(marker),
            "missing modularity marker {marker}"
        );
    }
    let roadmap =
        fs::read_to_string(root().join("docs/architecture_modernization_registry.toml")).unwrap();
    assert!(roadmap.contains("completed_phase = 25"));
    assert!(roadmap.contains("path = \"crates/moo-daemon-core/src/daemon/service_watchlist.rs\""));
}
