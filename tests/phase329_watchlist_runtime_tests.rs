use moo::WatchlistGroupName;
use moo_daemon_core::daemon::DaemonRuntimeConfig;
use std::sync::{Mutex, OnceLock};

fn with_watchlist_group_env<T>(value: Option<&str>, test: impl FnOnce() -> T) -> T {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    let _guard = LOCK.get_or_init(|| Mutex::new(())).lock().unwrap();
    let key = "MOO_WATCHLIST_GROUP";
    let original = std::env::var(key).ok();
    match value {
        Some(value) => std::env::set_var(key, value),
        None => std::env::remove_var(key),
    }
    let result = test();
    match original {
        Some(value) => std::env::set_var(key, value),
        None => std::env::remove_var(key),
    }
    result
}

#[test]
fn configured_watchlist_group_api_round_trip() {
    let req = moo::IpcMessage::Request(moo::IpcRequest::GetConfiguredWatchlistGroup {
        request_id: Some(1),
    });
    let json = serde_json::to_string(&req).unwrap();
    let decoded: moo::IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(req, decoded);
}

#[test]
fn configured_watchlist_sec_request_round_trip() {
    let req = moo::IpcMessage::Request(moo::IpcRequest::GetConfiguredWatchlistSecurities {
        request_id: Some(2),
    });
    let json = serde_json::to_string(&req).unwrap();
    let decoded: moo::IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(req, decoded);
}

#[test]
fn modify_configured_watchlist_request_round_trip() {
    let req = moo::IpcMessage::Request(moo::IpcRequest::ModifyConfiguredWatchlist {
        request_id: Some(3),
        mutation_id: 1,
        base_membership_generation: 1,
        base_connection_generation: 1,
        group_name: moo::WatchlistGroupName::new("RustTest").unwrap(),
        operation: moo::WatchlistModifyOperation::Add,
        symbols: vec![moo::Security::new(moo::Market::Us, "AAPL")],
    });
    let json = serde_json::to_string(&req).unwrap();
    let decoded: moo::IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(req, decoded);
}

#[test]
fn configured_watchlist_group_response_round_trip() {
    let resp = moo::IpcMessage::Response(moo::IpcResponse::ConfiguredWatchlistGroup {
        request_id: Some(1),
        group_name: Some(WatchlistGroupName::new("TestGroup").unwrap()),
    });
    let json = serde_json::to_string(&resp).unwrap();
    let decoded: moo::IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(resp, decoded);

    let resp_none = moo::IpcMessage::Response(moo::IpcResponse::ConfiguredWatchlistGroup {
        request_id: Some(2),
        group_name: None,
    });
    let json = serde_json::to_string(&resp_none).unwrap();
    let decoded: moo::IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(resp_none, decoded);
}

#[test]
fn config_env_parses_unicode_group() {
    with_watchlist_group_env(Some("測試組"), || {
        let config = DaemonRuntimeConfig::from_env().unwrap();
        assert_eq!(config.watchlist_group.unwrap().as_str(), "測試組");
    });
}

#[test]
fn config_env_none_when_unset() {
    with_watchlist_group_env(None, || {
        let config = DaemonRuntimeConfig::from_env().unwrap();
        assert!(config.watchlist_group.is_none());
    });
}

#[test]
fn config_env_empty_fails() {
    with_watchlist_group_env(Some(""), || {
        assert!(DaemonRuntimeConfig::from_env().is_err());
    });
}

#[test]
fn config_env_whitespace_fails() {
    with_watchlist_group_env(Some("   "), || {
        assert!(DaemonRuntimeConfig::from_env().is_err());
    });
}

#[test]
fn watchlist_error_variant_round_trip() {
    let resp = moo::IpcMessage::Response(moo::IpcResponse::WatchlistError {
        request_id: Some(1),
        message: "WatchlistGroupNotConfigured".into(),
    });
    let json = serde_json::to_string(&resp).unwrap();
    let decoded: moo::IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(resp, decoded);
}
