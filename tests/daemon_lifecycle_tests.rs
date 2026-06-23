use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex as StdMutex, OnceLock},
    time::Duration,
};

use moo::{
    cleanup_socket_path,
    daemon::{
        lifecycle::{load_persisted_subscriptions_for_startup, restore_persisted_subscriptions},
        service::{read_subscriptions, write_subscriptions},
        DaemonWatchlistClient,
    },
    ipc::{IpcCodec, JsonIpcCodec},
    prepare_socket_path, BasicQuoteStream, DaemonQuoteClient, DaemonRuntimeConfig, DaemonService,
    GetBasicQuoteResult, IpcMessage, IpcRequest, IpcResponse, Market, MooError,
    PersistedSubscription, Security, SubType, WatchlistGroup, WatchlistGroupTypeFilter,
    WatchlistItem, WatchlistModifyOp,
};
use tokio::sync::Mutex;

fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<StdMutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| StdMutex::new(())).lock().unwrap()
}

fn us_aapl() -> Security {
    Security {
        market: Market::Us,
        code: "AAPL".to_string(),
    }
}

#[derive(Default)]
struct FakeQuoteClient {
    subscribe_calls: Mutex<Vec<(Vec<Security>, Vec<SubType>)>>,
}

impl FakeQuoteClient {
    async fn subscribe_call_count(&self) -> usize {
        self.subscribe_calls.lock().await.len()
    }
}

impl DaemonWatchlistClient for FakeQuoteClient {
    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn get_user_security_groups_by_type<'a>(
        &'a self,
        _group_type: WatchlistGroupTypeFilter,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn get_user_securities<'a>(
        &'a self,
        _group_name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn modify_user_security<'a>(
        &'a self,
        _group_name: &'a str,
        _op: WatchlistModifyOp,
        _securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
    }
}

impl DaemonQuoteClient for FakeQuoteClient {
    fn subscribe_push_stream(&self) -> BasicQuoteStream {
        panic!("not used in lifecycle tests")
    }

    fn subscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.subscribe_calls
                .lock()
                .await
                .push((securities, sub_types));
            Ok(())
        })
    }

    fn unsubscribe<'a>(
        &'a self,
        _securities: Vec<Security>,
        _sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
    }

    fn get_basic_quote<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetBasicQuoteResult>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(securities
                .into_iter()
                .map(|security| GetBasicQuoteResult {
                    security,
                    quote: None,
                })
                .collect())
        })
    }
}

#[test]
fn daemon_runtime_config_default_values() {
    let config = DaemonRuntimeConfig::default();
    assert_eq!(
        config.ipc_socket_path,
        std::path::PathBuf::from("/tmp/moo.sock")
    );
    assert_eq!(
        config.subscription_state_path,
        std::path::PathBuf::from("data/subscriptions.json")
    );
    assert_eq!(config.log_level, "info");
    assert_eq!(
        config.watchlist_bootstrap_mode,
        moo::WatchlistBootstrapMode::CustomGroupsOnly
    );
    assert_eq!(config.basic_quote_unsub_delay_ms, 30_000);
}

#[test]
fn daemon_runtime_config_env_override() {
    let _guard = env_lock();
    std::env::set_var("MOO_IPC_SOCKET_PATH", "/tmp/moo-test-env.sock");
    std::env::set_var("MOO_SUBSCRIPTION_STATE_PATH", "data/test-state.json");
    std::env::set_var("MOO_LOG_LEVEL", "debug");
    std::env::set_var("MOO_WATCHLIST_BOOTSTRAP_MODE", "all_group_only");
    std::env::set_var("MOO_BASIC_QUOTE_UNSUB_DELAY_MS", "1234");
    let config = DaemonRuntimeConfig::from_env().unwrap();
    std::env::remove_var("MOO_IPC_SOCKET_PATH");
    std::env::remove_var("MOO_SUBSCRIPTION_STATE_PATH");
    std::env::remove_var("MOO_LOG_LEVEL");
    std::env::remove_var("MOO_WATCHLIST_BOOTSTRAP_MODE");
    std::env::remove_var("MOO_BASIC_QUOTE_UNSUB_DELAY_MS");

    assert_eq!(
        config.ipc_socket_path,
        std::path::PathBuf::from("/tmp/moo-test-env.sock")
    );
    assert_eq!(
        config.subscription_state_path,
        std::path::PathBuf::from("data/test-state.json")
    );
    assert_eq!(config.log_level, "debug");
    assert_eq!(
        config.watchlist_bootstrap_mode,
        moo::WatchlistBootstrapMode::AllGroupOnly
    );
    assert_eq!(config.basic_quote_unsub_delay_ms, 1234);
}

#[test]
fn daemon_runtime_config_invalid_basic_quote_unsub_delay_is_rejected() {
    let _guard = env_lock();
    std::env::set_var("MOO_BASIC_QUOTE_UNSUB_DELAY_MS", "not-a-number");
    let err = DaemonRuntimeConfig::from_env().unwrap_err();
    std::env::remove_var("MOO_BASIC_QUOTE_UNSUB_DELAY_MS");
    assert!(err
        .to_string()
        .contains("MOO_BASIC_QUOTE_UNSUB_DELAY_MS must be a non-negative integer"));
}

#[test]
fn daemon_runtime_config_zero_basic_quote_unsub_delay_is_allowed() {
    let _guard = env_lock();
    std::env::set_var("MOO_BASIC_QUOTE_UNSUB_DELAY_MS", "0");
    let config = DaemonRuntimeConfig::from_env().unwrap();
    std::env::remove_var("MOO_BASIC_QUOTE_UNSUB_DELAY_MS");
    assert_eq!(config.basic_quote_unsub_delay_ms, 0);
}

#[cfg(unix)]
#[tokio::test]
async fn socket_path_old_socket_can_be_deleted() {
    let path = std::env::temp_dir().join(format!("moo-old-socket-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    drop(listener);

    prepare_socket_path(&path).unwrap();
    assert!(!path.exists());
    cleanup_socket_path(&path).unwrap();
}

#[test]
fn socket_path_regular_file_is_not_deleted() {
    let path = std::env::temp_dir().join(format!("moo-regular-file-{}.sock", std::process::id()));
    std::fs::write(&path, b"not a socket").unwrap();

    let err = prepare_socket_path(&path).unwrap_err();
    let content = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);

    assert!(err.to_string().contains("not a Unix socket"));
    assert_eq!(content, b"not a socket");
}

#[test]
fn ipc_status_request_response_serializes() {
    let codec = JsonIpcCodec;
    let request = IpcMessage::Request(IpcRequest::GetStatus {
        request_id: Some(7),
    });
    let decoded = codec.decode(&codec.encode(&request).unwrap()).unwrap();
    assert_eq!(decoded, request);

    let response = IpcMessage::Response(IpcResponse::Status {
        request_id: Some(7),
        status: moo::DaemonStatus {
            stats: moo::daemon::DaemonStats::default(),
            subscriber_count: 1,
            subscription_count: 2,
            pending_unsubscribe_count: 3,
        },
    });
    let decoded = codec.decode(&codec.encode(&response).unwrap()).unwrap();
    assert_eq!(decoded, response);
}

#[test]
fn daemon_runtime_config_selected_custom_groups_override() {
    let _guard = env_lock();
    std::env::set_var("MOO_WATCHLIST_BOOTSTRAP_MODE", "selected_custom_groups");
    let config = DaemonRuntimeConfig::from_env().unwrap();
    std::env::remove_var("MOO_WATCHLIST_BOOTSTRAP_MODE");

    assert_eq!(
        config.watchlist_bootstrap_mode,
        moo::WatchlistBootstrapMode::SelectedCustomGroups
    );
}

#[test]
fn daemon_runtime_config_none_override() {
    let _guard = env_lock();
    std::env::set_var("MOO_WATCHLIST_BOOTSTRAP_MODE", "none");
    let config = DaemonRuntimeConfig::from_env().unwrap();
    std::env::remove_var("MOO_WATCHLIST_BOOTSTRAP_MODE");

    assert_eq!(
        config.watchlist_bootstrap_mode,
        moo::WatchlistBootstrapMode::None
    );
}

#[tokio::test]
async fn get_status_does_not_modify_subscription_table() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service =
        DaemonService::with_quote_client(fake, std::env::temp_dir(), Duration::from_secs(60));
    let before = service.persisted_entries().await;
    let status = service.status().await;
    let after = service.persisted_entries().await;

    assert_eq!(status.subscriber_count, 0);
    assert_eq!(status.subscription_count, 0);
    assert_eq!(before, after);
}

#[test]
fn missing_persisted_file_loads_empty() {
    let path = std::env::temp_dir().join(format!("moo-missing-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&path);

    let entries = load_persisted_subscriptions_for_startup(&path).unwrap();

    assert!(entries.is_empty());
}

#[test]
fn broken_persisted_json_returns_error() {
    let path = std::env::temp_dir().join(format!("moo-broken-{}.json", std::process::id()));
    std::fs::write(&path, b"not json").unwrap();

    let err = load_persisted_subscriptions_for_startup(&path).unwrap_err();
    let _ = std::fs::remove_file(&path);

    assert!(matches!(err, MooError::PersistenceError(_)));
    assert!(err.to_string().contains(path.to_string_lossy().as_ref()));
}

#[tokio::test]
async fn restore_persisted_subscriptions_does_not_create_subscriber() {
    let fake = Arc::new(FakeQuoteClient::default());
    let path = std::env::temp_dir().join(format!("moo-restore-{}.json", std::process::id()));
    let service = DaemonService::with_quote_client(fake.clone(), &path, Duration::from_secs(60));
    let entries = vec![PersistedSubscription {
        security: us_aapl(),
        sub_type: SubType::Basic,
    }];

    restore_persisted_subscriptions(&service, entries.clone())
        .await
        .unwrap();
    service.persist_current_subscriptions().await.unwrap();
    let loaded = read_subscriptions(&path).unwrap();
    let _ = std::fs::remove_file(&path);

    assert_eq!(fake.subscribe_call_count().await, 1);
    assert_eq!(service.status().await.subscriber_count, 0);
    assert_eq!(service.subscription_count().await, 1);
    assert_eq!(service.status().await.subscription_count, 1);
    assert_eq!(loaded, entries);
}

#[test]
fn write_and_load_persisted_subscriptions_round_trip_for_lifecycle() {
    let path =
        std::env::temp_dir().join(format!("moo-lifecycle-state-{}.json", std::process::id()));
    let entries = vec![PersistedSubscription {
        security: us_aapl(),
        sub_type: SubType::Basic,
    }];
    write_subscriptions(&path, &entries).unwrap();
    let loaded = load_persisted_subscriptions_for_startup(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(loaded, entries);
}
