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

/// Check that `SubscribeEvents` only appears in allowed files.
/// Allowed: canonical event reader in moo-gui.rs, test helper code.
/// Forbidden: gui_client, panels, gui, chart modules, bootstrap path.
#[test]
fn architecture_guard_subscribe_events_only_in_canonical_path() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));

    // Files that are allowed to contain SubscribeEvents
    let allowed_files = [
        "src/bin/moo-gui.rs", // canonical event reader
    ];

    // Files that must NOT contain SubscribeEvents
    let forbidden_files = [
        "src/gui_client.rs",            // one-shot IPC helpers only
        "src/gui.rs",                   // store/event dispatch only
        "src/panels.rs",                // panel rendering only
        "src/chart/candle.rs",          // chart rendering only
        "src/chart/timeline.rs",        // chart rendering only
        "src/client.rs",                // API client
        "src/bin/moo-gui-bootstrap.rs", // bootstrap probe
    ];

    // Check forbidden files first
    for rel_path in &forbidden_files {
        let path = repo_root.join(rel_path);
        if path.exists() {
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            assert!(
                !source.contains("SubscribeEvents"),
                "SubscribeEvents found in forbidden file: {}",
                rel_path
            );
        }
    }

    // Count occurrences in allowed files
    let mut total_allowed = 0;
    for rel_path in &allowed_files {
        let path = repo_root.join(rel_path);
        if path.exists() {
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
            let count = source.matches("SubscribeEvents").count();
            total_allowed += count;
        }
    }

    // SubscribeEvents should appear in the canonical event reader (at least once)
    assert!(
        total_allowed >= 1,
        "SubscribeEvents not found in canonical event reader"
    );
}

#[test]
fn architecture_guard_gui_module_does_not_access_opend() {
    let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    scan_file_for_forbidden(&repo_root.join("src/gui.rs"), "GUI module (src/gui.rs)");
}

#[test]
fn domain_types_do_not_require_generated_proto() {
    let security = Security::new(Market::Us, "AAPL");
    assert_eq!(security.code, "AAPL");
}

#[test]
fn unknown_market_state_is_preserved() {
    let state = moo::opend::market_state::map_market_state(123456);
    assert_eq!(state, MarketStateKind::Unknown(123456));
}
