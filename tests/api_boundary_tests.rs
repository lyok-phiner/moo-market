use moo::{Market, MarketStateKind, Security};

const FORBIDDEN_TOKENS: &[&str] = &[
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

fn scan_file_for_forbidden(path: &std::path::Path, label: &str) {
    let source = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    for token in FORBIDDEN_TOKENS {
        assert!(
            !source.contains(token),
            "{label} contains forbidden OpenD token: {token}"
        );
    }
}

#[test]
fn architecture_guard_gui_binary_does_not_access_opend_directly() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    scan_file_for_forbidden(
        &repo_root.join("src/bin/moo-gui.rs"),
        "GUI iced binary (src/bin/moo-gui.rs)",
    );
}

#[test]
fn architecture_guard_gui_bootstrap_binary_does_not_access_opend() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    scan_file_for_forbidden(
        &repo_root.join("src/bin/moo-gui-bootstrap.rs"),
        "GUI bootstrap binary (src/bin/moo-gui-bootstrap.rs)",
    );
}

#[test]
fn architecture_guard_gui_module_does_not_access_opend() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    scan_file_for_forbidden(&repo_root.join("src/gui.rs"), "GUI module (src/gui.rs)");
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
