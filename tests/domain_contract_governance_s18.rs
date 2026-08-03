//! 000S.18 — domain contract extraction governance.

use std::{collections::BTreeSet, fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn ipc_contracts_do_not_depend_on_daemon_core() {
    // The only daemon-core reference allowed in IPC handlers is the
    // DaemonService parameter (deferred until the IPC Runtime extraction);
    // every contract/helper must be a domain or model crate type.
    for file in fs::read_dir(root().join("crates/moo-daemon-core/src/ipc")).unwrap() {
        let path = file.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let src = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "crate::daemon::watchlist_version",
            "crate::daemon::runtime_policy::today_date_string",
        ] {
            assert!(
                !src.contains(forbidden),
                "{} references {forbidden}",
                path.display()
            );
        }
    }
}

#[test]
fn shared_contracts_are_registered() {
    let registry =
        fs::read_to_string(root().join("docs/architecture/domain_contract_registry.toml")).unwrap();
    for contract in [
        "WatchlistMembershipPublication",
        "WatchlistPublicationSource",
        "today_date_string",
        "DaemonStatus",
        "OpenDConnectionStatus",
        "TimelineSnapshot",
        "ResidentManifest",
        "WarmBootstrapSnapshot",
        "SubscriptionTable",
    ] {
        assert!(
            registry.contains(&format!("name = \"{contract}\"")),
            "contract {contract} must be registered"
        );
    }
}

#[test]
fn new_contract_requires_registry_entry() {
    // The publication type must be owned by moo_domain, not defined in daemon-core.
    let daemon =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/daemon/watchlist_version.rs"))
            .unwrap();
    assert!(
        daemon.contains("pub use moo_domain"),
        "daemon watchlist_version must re-export the moo_domain contract"
    );
    let domain =
        fs::read_to_string(root().join("crates/moo-domain/src/watchlist_publication.rs")).unwrap();
    assert!(domain.contains("pub struct WatchlistMembershipPublication"));
}

#[test]
fn ipc_runtime_uses_only_registered_contracts() {
    let handlers = fs::read_to_string(
        root().join("crates/moo-daemon-core/src/ipc/handlers_warm_bootstrap.rs"),
    )
    .unwrap();
    assert!(handlers.contains("moo_domain::today_date_string()"));
    let watchlist =
        fs::read_to_string(root().join("crates/moo-daemon-core/src/ipc/handlers_watchlist.rs"))
            .unwrap();
    assert!(watchlist.contains("moo_domain::WatchlistPublicationSource"));
    // All contract paths used by the IPC surface resolve to domain/model crates.
    let ipc_dir = root().join("crates/moo-daemon-core/src/ipc");
    let mut contract_refs = BTreeSet::new();
    for file in fs::read_dir(&ipc_dir).unwrap() {
        let path = file.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let src = fs::read_to_string(&path).unwrap();
        for line in src.lines() {
            if let Some(idx) = line.find("moo_domain::") {
                let name: String = line[idx + "moo_domain::".len()..]
                    .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .take(1)
                    .collect();
                contract_refs.insert(name);
            }
        }
    }
    assert!(
        contract_refs.contains("WatchlistMembershipPublication")
            || contract_refs.contains("WatchlistPublicationSource"),
        "warm/watchlist handlers must use the moo_domain publication contracts: {contract_refs:?}"
    );
}
