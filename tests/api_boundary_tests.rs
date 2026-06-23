use moo::{Market, MarketStateKind, Security};

#[test]
fn architecture_guard_gui_binary_does_not_access_opend_directly() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let gui_bin_path = repo_root.join("src/bin/moo-gui.rs");
    let source = std::fs::read_to_string(&gui_bin_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", gui_bin_path.display()));
    let forbidden = [
        "opend",
        "OpendRequester",
        "OpendTransport",
        "OpendRateLimit",
        "MooClient",
        "transport.request",
        "raw_request",
        "Qot_",
        "proto::",
        "subscribe_push_stream",
        "get_basic_quote",
        "init_connect",
    ];
    for token in &forbidden {
        assert!(
            !source.contains(token),
            "GUI binary contains forbidden OpenD token: {token}"
        );
    }
}

#[test]
fn domain_types_do_not_require_generated_proto() {
    let security = Security {
        market: Market::Us,
        code: "AAPL".to_string(),
    };
    assert_eq!(security.code, "AAPL");
}

#[test]
fn unknown_market_state_is_preserved() {
    let state = moo::opend::market_state::map_market_state(123456);
    assert_eq!(state, MarketStateKind::Unknown(123456));
}
