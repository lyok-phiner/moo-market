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
    daemon::{
        run_basic_quote_unsub_drain_loop, run_kline_unsub_drain_loop,
        run_order_book_unsub_drain_loop, run_ticker_unsub_drain_loop,
        run_timeline_unsub_drain_loop, FeedLeaseOwner,
    },
    ipc::{IpcCodec, JsonIpcCodec},
    prepare_socket_path, BasicQuotePolicyStats, BasicQuoteStream, DaemonQuoteClient,
    DaemonRuntimeConfig, DaemonService, GetBasicQuoteResult, GetCandlesResult, GetOrderBookResult,
    GetTickerResult, GetTimelineResult, IpcMessage, IpcRequest, IpcResponse, KlinePeriod, Market,
    MarketDataFeed, MooError, PersistedSubscription, Security, SubType, SubscriberId,
    WatchlistGroup, WatchlistGroupTypeFilter, WatchlistItem, WatchlistModifyOp,
};
use tokio::sync::Mutex;

fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<StdMutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| StdMutex::new(())).lock().unwrap()
}

fn us_aapl() -> Security {
    Security::new(Market::Us, "AAPL")
}

#[derive(Default)]
struct FakeQuoteClient {
    subscribe_calls: Mutex<Vec<(Vec<Security>, Vec<SubType>)>>,
    unsubscribe_calls: Mutex<Vec<(Vec<Security>, Vec<SubType>)>>,
    unsubscribe_error: Mutex<Option<String>>,
    fail_request_history_kline: std::sync::atomic::AtomicBool,
    market_state_config: tokio::sync::Mutex<Option<Vec<moo::MarketState>>>,
}

impl FakeQuoteClient {
    async fn subscribe_call_count(&self) -> usize {
        self.subscribe_calls.lock().await.len()
    }

    async fn unsubscribe_call_count(&self) -> usize {
        self.unsubscribe_calls.lock().await.len()
    }

    async fn set_unsubscribe_error(&self, message: impl Into<String>) {
        *self.unsubscribe_error.lock().await = Some(message.into());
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
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.unsubscribe_calls
                .lock()
                .await
                .push((securities, sub_types));
            if let Some(message) = self.unsubscribe_error.lock().await.clone() {
                return Err(MooError::OpendNotReady(message));
            }
            Ok(())
        })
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

    fn get_market_snapshot<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<
        Box<dyn Future<Output = Result<Vec<moo::GetMarketSnapshotResult>, MooError>> + Send + 'a>,
    > {
        Box::pin(async move {
            Ok(securities
                .into_iter()
                .map(|security| moo::GetMarketSnapshotResult {
                    security,
                    quote: None,
                })
                .collect())
        })
    }

    fn get_order_book<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetOrderBookResult>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(securities
                .into_iter()
                .map(|security| GetOrderBookResult {
                    security,
                    snapshot: None,
                })
                .collect())
        })
    }

    fn get_ticker<'a>(
        &'a self,
        security: Security,
        _limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetTickerResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(GetTickerResult {
                security,
                items: Vec::new(),
                update_time: None,
                freshness: None,
            })
        })
    }

    fn get_candles<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        _limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetCandlesResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(GetCandlesResult {
                security,
                period,
                candles: Vec::new(),
                update_time: None,
                freshness: None,
            })
        })
    }

    fn request_history_kline<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        _begin_time: &'a str,
        _end_time: &'a str,
        _max_count: i32,
    ) -> Pin<
        Box<
            dyn Future<
                    Output = Result<
                        moo::opend::request_history_kline::GetHistoryKlineResult,
                        MooError,
                    >,
                > + Send
                + 'a,
        >,
    > {
        let fail = self
            .fail_request_history_kline
            .load(std::sync::atomic::Ordering::SeqCst);
        Box::pin(async move {
            if fail {
                return Err(MooError::Internal("simulated fetch failure".into()));
            }
            Ok(moo::opend::request_history_kline::GetHistoryKlineResult {
                security,
                period,
                candles: Vec::new(),
                freshness: None,
                next_req_key: None,
            })
        })
    }

    fn get_us_five_minute_gainers<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<moo::PeriodRankResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(moo::PeriodRankResult {
                all_count: 0,
                entries: Vec::new(),
            })
        })
    }

    fn get_timeline<'a>(
        &'a self,
        security: Security,
    ) -> Pin<Box<dyn Future<Output = Result<GetTimelineResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(GetTimelineResult {
                security,
                points: Vec::new(),
                update_time: None,
                freshness: None,
            })
        })
    }

    fn get_market_state<'a>(
        &'a self,
        _securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<moo::MarketState>, MooError>> + Send + 'a>> {
        // Clone the config synchronously since Box::pin needs a sync initializer
        let config = self
            .market_state_config
            .try_lock()
            .ok()
            .and_then(|g| g.clone());
        Box::pin(async move {
            if let Some(states) = config {
                Ok(states)
            } else {
                Ok(Vec::new())
            }
        })
    }

    fn get_rise_fall_distribution<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<moo::MarketBreadthSnapshot, MooError>> + Send + 'a>>
    {
        Box::pin(async move {
            Err(MooError::OpendNotReady(
                "not configured for test".to_string(),
            ))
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
    assert_eq!(config.basic_quote_unsub_drain_interval_ms, 1_000);
}

#[test]
fn daemon_runtime_config_order_book_defaults() {
    let config = DaemonRuntimeConfig::default();
    assert_eq!(config.order_book_unsub_delay_ms, 30_000);
    assert_eq!(config.order_book_unsub_drain_interval_ms, 1_000);
}

#[test]
fn daemon_runtime_config_ticker_defaults() {
    let config = DaemonRuntimeConfig::default();
    assert_eq!(config.ticker_unsub_delay_ms, 30_000);
    assert_eq!(config.ticker_unsub_drain_interval_ms, 1_000);
}

#[test]
fn daemon_runtime_config_kline_defaults() {
    let config = DaemonRuntimeConfig::default();
    assert_eq!(config.kline_unsub_delay_ms, 30_000);
    assert_eq!(config.kline_unsub_drain_interval_ms, 1_000);
}

#[test]
fn daemon_runtime_config_timeline_defaults() {
    let config = DaemonRuntimeConfig::default();
    assert_eq!(config.timeline_unsub_delay_ms, 30_000);
    assert_eq!(config.timeline_unsub_drain_interval_ms, 1_000);
}

#[test]
fn daemon_runtime_config_env_override() {
    let _guard = env_lock();
    std::env::set_var("MOO_IPC_SOCKET_PATH", "/tmp/moo-test-env.sock");
    std::env::set_var("MOO_SUBSCRIPTION_STATE_PATH", "data/test-state.json");
    std::env::set_var("MOO_LOG_LEVEL", "debug");
    std::env::set_var("MOO_WATCHLIST_BOOTSTRAP_MODE", "all_group_only");
    std::env::set_var("MOO_BASIC_QUOTE_UNSUB_DELAY_MS", "1234");
    std::env::set_var("MOO_BASIC_QUOTE_UNSUB_DRAIN_INTERVAL_MS", "123");
    std::env::set_var("MOO_ORDER_BOOK_UNSUB_DELAY_MS", "4321");
    std::env::set_var("MOO_ORDER_BOOK_UNSUB_DRAIN_INTERVAL_MS", "321");
    std::env::set_var("MOO_TICKER_UNSUB_DELAY_MS", "5555");
    std::env::set_var("MOO_TICKER_UNSUB_DRAIN_INTERVAL_MS", "444");
    std::env::set_var("MOO_KLINE_UNSUB_DELAY_MS", "6666");
    std::env::set_var("MOO_KLINE_UNSUB_DRAIN_INTERVAL_MS", "777");
    std::env::set_var("MOO_TIMELINE_UNSUB_DELAY_MS", "8888");
    std::env::set_var("MOO_TIMELINE_UNSUB_DRAIN_INTERVAL_MS", "999");
    let config = DaemonRuntimeConfig::from_env().unwrap();
    std::env::remove_var("MOO_IPC_SOCKET_PATH");
    std::env::remove_var("MOO_SUBSCRIPTION_STATE_PATH");
    std::env::remove_var("MOO_LOG_LEVEL");
    std::env::remove_var("MOO_WATCHLIST_BOOTSTRAP_MODE");
    std::env::remove_var("MOO_BASIC_QUOTE_UNSUB_DELAY_MS");
    std::env::remove_var("MOO_BASIC_QUOTE_UNSUB_DRAIN_INTERVAL_MS");
    std::env::remove_var("MOO_ORDER_BOOK_UNSUB_DELAY_MS");
    std::env::remove_var("MOO_ORDER_BOOK_UNSUB_DRAIN_INTERVAL_MS");
    std::env::remove_var("MOO_TICKER_UNSUB_DELAY_MS");
    std::env::remove_var("MOO_TICKER_UNSUB_DRAIN_INTERVAL_MS");
    std::env::remove_var("MOO_KLINE_UNSUB_DELAY_MS");
    std::env::remove_var("MOO_KLINE_UNSUB_DRAIN_INTERVAL_MS");
    std::env::remove_var("MOO_TIMELINE_UNSUB_DELAY_MS");
    std::env::remove_var("MOO_TIMELINE_UNSUB_DRAIN_INTERVAL_MS");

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
    assert_eq!(config.basic_quote_unsub_drain_interval_ms, 123);
    assert_eq!(config.order_book_unsub_delay_ms, 4321);
    assert_eq!(config.order_book_unsub_drain_interval_ms, 321);
    assert_eq!(config.ticker_unsub_delay_ms, 5555);
    assert_eq!(config.ticker_unsub_drain_interval_ms, 444);
    assert_eq!(config.kline_unsub_delay_ms, 6666);
    assert_eq!(config.kline_unsub_drain_interval_ms, 777);
    assert_eq!(config.timeline_unsub_delay_ms, 8888);
    assert_eq!(config.timeline_unsub_drain_interval_ms, 999);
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
fn daemon_runtime_config_invalid_basic_quote_unsub_drain_interval_is_rejected() {
    let _guard = env_lock();
    std::env::set_var("MOO_BASIC_QUOTE_UNSUB_DRAIN_INTERVAL_MS", "not-a-number");
    let err = DaemonRuntimeConfig::from_env().unwrap_err();
    std::env::remove_var("MOO_BASIC_QUOTE_UNSUB_DRAIN_INTERVAL_MS");
    assert!(err
        .to_string()
        .contains("MOO_BASIC_QUOTE_UNSUB_DRAIN_INTERVAL_MS must be a positive integer"));
}

#[test]
fn daemon_runtime_config_zero_basic_quote_unsub_drain_interval_is_rejected() {
    let _guard = env_lock();
    std::env::set_var("MOO_BASIC_QUOTE_UNSUB_DRAIN_INTERVAL_MS", "0");
    let err = DaemonRuntimeConfig::from_env().unwrap_err();
    std::env::remove_var("MOO_BASIC_QUOTE_UNSUB_DRAIN_INTERVAL_MS");
    assert!(err
        .to_string()
        .contains("MOO_BASIC_QUOTE_UNSUB_DRAIN_INTERVAL_MS must be greater than zero"));
}

#[test]
fn daemon_runtime_config_order_book_invalid_delay_is_rejected() {
    let _guard = env_lock();
    std::env::set_var("MOO_ORDER_BOOK_UNSUB_DELAY_MS", "not-a-number");
    let err = DaemonRuntimeConfig::from_env().unwrap_err();
    std::env::remove_var("MOO_ORDER_BOOK_UNSUB_DELAY_MS");
    assert!(err
        .to_string()
        .contains("MOO_ORDER_BOOK_UNSUB_DELAY_MS must be a non-negative integer"));
}

#[test]
fn daemon_runtime_config_order_book_invalid_drain_interval_is_rejected() {
    let _guard = env_lock();
    std::env::set_var("MOO_ORDER_BOOK_UNSUB_DRAIN_INTERVAL_MS", "not-a-number");
    let err = DaemonRuntimeConfig::from_env().unwrap_err();
    std::env::remove_var("MOO_ORDER_BOOK_UNSUB_DRAIN_INTERVAL_MS");
    assert!(err
        .to_string()
        .contains("MOO_ORDER_BOOK_UNSUB_DRAIN_INTERVAL_MS must be a positive integer"));
}

#[test]
fn daemon_runtime_config_order_book_zero_drain_interval_is_rejected() {
    let _guard = env_lock();
    std::env::set_var("MOO_ORDER_BOOK_UNSUB_DRAIN_INTERVAL_MS", "0");
    let err = DaemonRuntimeConfig::from_env().unwrap_err();
    std::env::remove_var("MOO_ORDER_BOOK_UNSUB_DRAIN_INTERVAL_MS");
    assert!(err
        .to_string()
        .contains("MOO_ORDER_BOOK_UNSUB_DRAIN_INTERVAL_MS must be greater than zero"));
}

#[test]
fn daemon_runtime_config_order_book_zero_delay_is_allowed() {
    let _guard = env_lock();
    std::env::set_var("MOO_ORDER_BOOK_UNSUB_DELAY_MS", "0");
    let config = DaemonRuntimeConfig::from_env().unwrap();
    std::env::remove_var("MOO_ORDER_BOOK_UNSUB_DELAY_MS");
    assert_eq!(config.order_book_unsub_delay_ms, 0);
}

#[test]
fn daemon_runtime_config_ticker_invalid_delay_is_rejected() {
    let _guard = env_lock();
    std::env::set_var("MOO_TICKER_UNSUB_DELAY_MS", "not-a-number");
    let err = DaemonRuntimeConfig::from_env().unwrap_err();
    std::env::remove_var("MOO_TICKER_UNSUB_DELAY_MS");
    assert!(err
        .to_string()
        .contains("MOO_TICKER_UNSUB_DELAY_MS must be a non-negative integer"));
}

#[test]
fn daemon_runtime_config_ticker_invalid_drain_interval_is_rejected() {
    let _guard = env_lock();
    std::env::set_var("MOO_TICKER_UNSUB_DRAIN_INTERVAL_MS", "not-a-number");
    let err = DaemonRuntimeConfig::from_env().unwrap_err();
    std::env::remove_var("MOO_TICKER_UNSUB_DRAIN_INTERVAL_MS");
    assert!(err
        .to_string()
        .contains("MOO_TICKER_UNSUB_DRAIN_INTERVAL_MS must be a positive integer"));
}

#[test]
fn daemon_runtime_config_ticker_zero_drain_interval_is_rejected() {
    let _guard = env_lock();
    std::env::set_var("MOO_TICKER_UNSUB_DRAIN_INTERVAL_MS", "0");
    let err = DaemonRuntimeConfig::from_env().unwrap_err();
    std::env::remove_var("MOO_TICKER_UNSUB_DRAIN_INTERVAL_MS");
    assert!(err
        .to_string()
        .contains("MOO_TICKER_UNSUB_DRAIN_INTERVAL_MS must be greater than zero"));
}

#[test]
fn daemon_runtime_config_ticker_zero_delay_is_allowed() {
    let _guard = env_lock();
    std::env::set_var("MOO_TICKER_UNSUB_DELAY_MS", "0");
    let config = DaemonRuntimeConfig::from_env().unwrap();
    std::env::remove_var("MOO_TICKER_UNSUB_DELAY_MS");
    assert_eq!(config.ticker_unsub_delay_ms, 0);
}

#[test]
fn daemon_runtime_config_kline_invalid_delay_is_rejected() {
    let _guard = env_lock();
    std::env::set_var("MOO_KLINE_UNSUB_DELAY_MS", "not-a-number");
    let err = DaemonRuntimeConfig::from_env().unwrap_err();
    std::env::remove_var("MOO_KLINE_UNSUB_DELAY_MS");
    assert!(err
        .to_string()
        .contains("MOO_KLINE_UNSUB_DELAY_MS must be a non-negative integer"));
}

#[test]
fn daemon_runtime_config_kline_invalid_drain_interval_is_rejected() {
    let _guard = env_lock();
    std::env::set_var("MOO_KLINE_UNSUB_DRAIN_INTERVAL_MS", "not-a-number");
    let err = DaemonRuntimeConfig::from_env().unwrap_err();
    std::env::remove_var("MOO_KLINE_UNSUB_DRAIN_INTERVAL_MS");
    assert!(err
        .to_string()
        .contains("MOO_KLINE_UNSUB_DRAIN_INTERVAL_MS must be a positive integer"));
}

#[test]
fn daemon_runtime_config_kline_zero_drain_interval_is_rejected() {
    let _guard = env_lock();
    std::env::set_var("MOO_KLINE_UNSUB_DRAIN_INTERVAL_MS", "0");
    let err = DaemonRuntimeConfig::from_env().unwrap_err();
    std::env::remove_var("MOO_KLINE_UNSUB_DRAIN_INTERVAL_MS");
    assert!(err
        .to_string()
        .contains("MOO_KLINE_UNSUB_DRAIN_INTERVAL_MS must be greater than zero"));
}

#[test]
fn daemon_runtime_config_kline_zero_delay_is_allowed() {
    let _guard = env_lock();
    std::env::set_var("MOO_KLINE_UNSUB_DELAY_MS", "0");
    let config = DaemonRuntimeConfig::from_env().unwrap();
    std::env::remove_var("MOO_KLINE_UNSUB_DELAY_MS");
    assert_eq!(config.kline_unsub_delay_ms, 0);
}

#[test]
fn daemon_runtime_config_timeline_invalid_delay_is_rejected() {
    let _guard = env_lock();
    std::env::set_var("MOO_TIMELINE_UNSUB_DELAY_MS", "not-a-number");
    let err = DaemonRuntimeConfig::from_env().unwrap_err();
    std::env::remove_var("MOO_TIMELINE_UNSUB_DELAY_MS");
    assert!(err
        .to_string()
        .contains("MOO_TIMELINE_UNSUB_DELAY_MS must be a non-negative integer"));
}

#[test]
fn daemon_runtime_config_timeline_invalid_drain_interval_is_rejected() {
    let _guard = env_lock();
    std::env::set_var("MOO_TIMELINE_UNSUB_DRAIN_INTERVAL_MS", "not-a-number");
    let err = DaemonRuntimeConfig::from_env().unwrap_err();
    std::env::remove_var("MOO_TIMELINE_UNSUB_DRAIN_INTERVAL_MS");
    assert!(err
        .to_string()
        .contains("MOO_TIMELINE_UNSUB_DRAIN_INTERVAL_MS must be a positive integer"));
}

#[test]
fn daemon_runtime_config_timeline_zero_drain_interval_is_rejected() {
    let _guard = env_lock();
    std::env::set_var("MOO_TIMELINE_UNSUB_DRAIN_INTERVAL_MS", "0");
    let err = DaemonRuntimeConfig::from_env().unwrap_err();
    std::env::remove_var("MOO_TIMELINE_UNSUB_DRAIN_INTERVAL_MS");
    assert!(err
        .to_string()
        .contains("MOO_TIMELINE_UNSUB_DRAIN_INTERVAL_MS must be greater than zero"));
}

#[test]
fn daemon_runtime_config_timeline_zero_delay_is_allowed() {
    let _guard = env_lock();
    std::env::set_var("MOO_TIMELINE_UNSUB_DELAY_MS", "0");
    let config = DaemonRuntimeConfig::from_env().unwrap();
    std::env::remove_var("MOO_TIMELINE_UNSUB_DELAY_MS");
    assert_eq!(config.timeline_unsub_delay_ms, 0);
}

#[test]
fn daemon_runtime_config_zero_basic_quote_unsub_delay_is_allowed() {
    let _guard = env_lock();
    std::env::set_var("MOO_BASIC_QUOTE_UNSUB_DELAY_MS", "0");
    let config = DaemonRuntimeConfig::from_env().unwrap();
    std::env::remove_var("MOO_BASIC_QUOTE_UNSUB_DELAY_MS");
    assert_eq!(config.basic_quote_unsub_delay_ms, 0);
}

#[tokio::test]
async fn basic_quote_unsub_drain_loop_drains_due_pending_unsubscribe() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = Arc::new(
        DaemonService::with_quote_client_and_basic_quote_unsub_delay(
            fake.clone(),
            std::env::temp_dir(),
            Duration::from_secs(60),
            Duration::from_millis(0),
        ),
    );
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let loop_task = tokio::spawn(run_basic_quote_unsub_drain_loop(
        Arc::clone(&service),
        Duration::from_millis(5),
        shutdown_rx,
    ));

    service
        .ensure_symbol_feeds_for(
            FeedLeaseOwner::session(SubscriberId(1)),
            us_aapl(),
            vec![MarketDataFeed::BasicQuote],
        )
        .await
        .unwrap();
    service
        .release_symbol_feeds_for(
            FeedLeaseOwner::session(SubscriberId(1)),
            us_aapl(),
            vec![MarketDataFeed::BasicQuote],
        )
        .await
        .unwrap();

    wait_until(Duration::from_millis(200), || {
        let fake = fake.clone();
        async move { fake.unsubscribe_call_count().await == 1 }
    })
    .await;
    assert_eq!(service.basic_quote_pending_unsubscribe_count().await, 0);

    let _ = shutdown_tx.send(true);
    loop_task.await.unwrap();
}

#[tokio::test]
async fn basic_quote_unsub_drain_loop_does_not_drain_not_due_unsubscribe() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = Arc::new(
        DaemonService::with_quote_client_and_basic_quote_unsub_delay(
            fake.clone(),
            std::env::temp_dir(),
            Duration::from_secs(60),
            Duration::from_secs(60),
        ),
    );
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let loop_task = tokio::spawn(run_basic_quote_unsub_drain_loop(
        Arc::clone(&service),
        Duration::from_millis(5),
        shutdown_rx,
    ));

    service
        .ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::BasicQuote])
        .await
        .unwrap();
    service
        .release_symbol_feeds(us_aapl(), vec![MarketDataFeed::BasicQuote])
        .await
        .unwrap();

    tokio::time::sleep(Duration::from_millis(25)).await;
    assert_eq!(fake.unsubscribe_call_count().await, 0);
    assert_eq!(service.basic_quote_pending_unsubscribe_count().await, 1);

    let _ = shutdown_tx.send(true);
    loop_task.await.unwrap();
}

#[tokio::test]
async fn basic_quote_unsub_drain_loop_continues_after_unsubscribe_failure() {
    let fake = Arc::new(FakeQuoteClient::default());
    fake.set_unsubscribe_error("simulated unsubscribe failure")
        .await;
    let service = Arc::new(
        DaemonService::with_quote_client_and_basic_quote_unsub_delay(
            fake.clone(),
            std::env::temp_dir(),
            Duration::from_secs(60),
            Duration::from_millis(0),
        ),
    );
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let loop_task = tokio::spawn(run_basic_quote_unsub_drain_loop(
        Arc::clone(&service),
        Duration::from_millis(5),
        shutdown_rx,
    ));

    service
        .ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::BasicQuote])
        .await
        .unwrap();
    service
        .release_symbol_feeds(us_aapl(), vec![MarketDataFeed::BasicQuote])
        .await
        .unwrap();

    wait_until(Duration::from_millis(200), || {
        let fake = fake.clone();
        async move { fake.unsubscribe_call_count().await >= 2 }
    })
    .await;
    assert!(service.basic_quote_is_opend_subscribed(&us_aapl()).await);
    assert_eq!(service.basic_quote_pending_unsubscribe_count().await, 1);

    let _ = shutdown_tx.send(true);
    loop_task.await.unwrap();
}

#[tokio::test]
async fn ticker_unsub_drain_loop_drains_due_pending_unsubscribe() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = Arc::new(DaemonService::with_quote_client_and_ticker_unsub_delay(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
        Duration::from_millis(0),
        Duration::from_millis(0),
        Duration::from_millis(0),
    ));
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let loop_task = tokio::spawn(run_ticker_unsub_drain_loop(
        Arc::clone(&service),
        Duration::from_millis(5),
        shutdown_rx,
    ));

    service
        .ensure_symbol_feeds_for(
            FeedLeaseOwner::session(SubscriberId(1)),
            us_aapl(),
            vec![MarketDataFeed::Ticker],
        )
        .await
        .unwrap();
    service
        .release_symbol_feeds_for(
            FeedLeaseOwner::session(SubscriberId(1)),
            us_aapl(),
            vec![MarketDataFeed::Ticker],
        )
        .await
        .unwrap();

    wait_until(Duration::from_millis(200), || {
        let fake = fake.clone();
        async move { fake.unsubscribe_call_count().await == 1 }
    })
    .await;
    assert_eq!(service.ticker_pending_unsubscribe_count().await, 0);

    let _ = shutdown_tx.send(true);
    loop_task.await.unwrap();
}

#[tokio::test]
async fn basic_quote_unsub_drain_loop_stops_on_shutdown_before_tick() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = Arc::new(
        DaemonService::with_quote_client_and_basic_quote_unsub_delay(
            fake,
            std::env::temp_dir(),
            Duration::from_secs(60),
            Duration::from_millis(0),
        ),
    );
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let loop_task = tokio::spawn(run_basic_quote_unsub_drain_loop(
        service,
        Duration::from_secs(60),
        shutdown_rx,
    ));

    let _ = shutdown_tx.send(true);
    tokio::time::timeout(Duration::from_millis(100), loop_task)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn order_book_unsub_drain_loop_drains_due_pending_unsubscribe() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = Arc::new(DaemonService::with_quote_client_and_order_book_unsub_delay(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
        Duration::from_millis(0),
        Duration::from_millis(0),
    ));
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let loop_task = tokio::spawn(run_order_book_unsub_drain_loop(
        Arc::clone(&service),
        Duration::from_millis(5),
        shutdown_rx,
    ));

    service
        .ensure_symbol_feeds_for(
            FeedLeaseOwner::session(SubscriberId(1)),
            us_aapl(),
            vec![MarketDataFeed::OrderBook],
        )
        .await
        .unwrap();
    service
        .release_symbol_feeds_for(
            FeedLeaseOwner::session(SubscriberId(1)),
            us_aapl(),
            vec![MarketDataFeed::OrderBook],
        )
        .await
        .unwrap();

    wait_until(Duration::from_millis(200), || {
        let fake = fake.clone();
        async move { fake.unsubscribe_call_count().await == 1 }
    })
    .await;
    assert_eq!(service.order_book_pending_unsubscribe_count().await, 0);

    let _ = shutdown_tx.send(true);
    loop_task.await.unwrap();
}

#[tokio::test]
async fn kline_unsub_drain_loop_drains_due_pending_unsubscribe() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = Arc::new(DaemonService::with_quote_client_and_kline_unsub_delay(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
        Duration::from_millis(0),
        Duration::from_millis(0),
        Duration::from_millis(0),
        Duration::from_millis(0),
    ));
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let loop_task = tokio::spawn(run_kline_unsub_drain_loop(
        Arc::clone(&service),
        Duration::from_millis(5),
        shutdown_rx,
    ));

    service
        .ensure_symbol_feeds_for(
            FeedLeaseOwner::session(SubscriberId(1)),
            us_aapl(),
            vec![MarketDataFeed::Kline {
                period: KlinePeriod::Min1,
            }],
        )
        .await
        .unwrap();
    service
        .release_symbol_feeds_for(
            FeedLeaseOwner::session(SubscriberId(1)),
            us_aapl(),
            vec![MarketDataFeed::Kline {
                period: KlinePeriod::Min1,
            }],
        )
        .await
        .unwrap();

    wait_until(Duration::from_millis(200), || {
        let fake = fake.clone();
        async move { fake.unsubscribe_call_count().await == 1 }
    })
    .await;

    let _ = shutdown_tx.send(true);
    loop_task.await.unwrap();
}

#[tokio::test]
async fn timeline_unsub_drain_loop_drains_due_pending_unsubscribe() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = Arc::new(DaemonService::with_quote_client_and_timeline_unsub_delay(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
        Duration::from_millis(0),
        Duration::from_millis(0),
        Duration::from_millis(0),
        Duration::from_millis(0),
        Duration::from_millis(0),
    ));
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let loop_task = tokio::spawn(run_timeline_unsub_drain_loop(
        Arc::clone(&service),
        Duration::from_millis(5),
        shutdown_rx,
    ));

    service
        .ensure_symbol_feeds_for(
            FeedLeaseOwner::session(SubscriberId(1)),
            us_aapl(),
            vec![MarketDataFeed::Timeline],
        )
        .await
        .unwrap();
    service
        .release_symbol_feeds_for(
            FeedLeaseOwner::session(SubscriberId(1)),
            us_aapl(),
            vec![MarketDataFeed::Timeline],
        )
        .await
        .unwrap();

    wait_until(Duration::from_millis(200), || {
        let fake = fake.clone();
        async move { fake.unsubscribe_call_count().await == 1 }
    })
    .await;

    let _ = shutdown_tx.send(true);
    loop_task.await.unwrap();
}

#[tokio::test]
async fn kline_unsub_drain_loop_stops_on_shutdown_before_tick() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = Arc::new(DaemonService::with_quote_client_and_kline_unsub_delay(
        fake,
        std::env::temp_dir(),
        Duration::from_secs(60),
        Duration::from_millis(0),
        Duration::from_millis(0),
        Duration::from_millis(0),
        Duration::from_millis(0),
    ));
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let loop_task = tokio::spawn(run_kline_unsub_drain_loop(
        service,
        Duration::from_secs(60),
        shutdown_rx,
    ));

    let _ = shutdown_tx.send(true);
    tokio::time::timeout(Duration::from_millis(100), loop_task)
        .await
        .unwrap()
        .unwrap();
}

/// Regression: all 5 drain loops stop cleanly on shutdown.
#[tokio::test]
async fn regression_all_drain_loops_stop_on_shutdown() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = Arc::new(DaemonService::with_quote_client_and_timeline_unsub_delay(
        fake,
        std::env::temp_dir(),
        Duration::from_secs(60),
        Duration::from_millis(0),
        Duration::from_millis(0),
        Duration::from_millis(0),
        Duration::from_millis(0),
        Duration::from_millis(0),
    ));

    let (bq_tx, bq_rx) = tokio::sync::watch::channel(false);
    let (ob_tx, ob_rx) = tokio::sync::watch::channel(false);
    let (tk_tx, tk_rx) = tokio::sync::watch::channel(false);
    let (kl_tx, kl_rx) = tokio::sync::watch::channel(false);
    let (tl_tx, tl_rx) = tokio::sync::watch::channel(false);

    let bq_task = tokio::spawn(run_basic_quote_unsub_drain_loop(
        Arc::clone(&service),
        Duration::from_secs(60),
        bq_rx,
    ));
    let ob_task = tokio::spawn(run_order_book_unsub_drain_loop(
        Arc::clone(&service),
        Duration::from_secs(60),
        ob_rx,
    ));
    let tk_task = tokio::spawn(run_ticker_unsub_drain_loop(
        Arc::clone(&service),
        Duration::from_secs(60),
        tk_rx,
    ));
    let kl_task = tokio::spawn(run_kline_unsub_drain_loop(
        Arc::clone(&service),
        Duration::from_secs(60),
        kl_rx,
    ));
    let tl_task = tokio::spawn(run_timeline_unsub_drain_loop(
        Arc::clone(&service),
        Duration::from_secs(60),
        tl_rx,
    ));

    // Send shutdown signal to all
    let _ = bq_tx.send(true);
    let _ = ob_tx.send(true);
    let _ = tk_tx.send(true);
    let _ = kl_tx.send(true);
    let _ = tl_tx.send(true);

    // All should stop within the timeout
    for (i, task) in [bq_task, ob_task, tk_task, kl_task, tl_task]
        .into_iter()
        .enumerate()
    {
        tokio::time::timeout(Duration::from_millis(100), task)
            .await
            .unwrap_or_else(|_| panic!("drain loop {i} did not stop in time"))
            .unwrap();
    }
}

async fn wait_until<F, Fut>(timeout: Duration, mut condition: F)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = bool>,
{
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if condition().await {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "condition was not met within {:?}",
            timeout
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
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
            opend: Default::default(),
            stats: moo::daemon::DaemonStats::default(),
            subscriber_count: 1,
            subscription_count: 2,
            pending_unsubscribe_count: 3,
            basic_quote_policy: BasicQuotePolicyStats {
                active_lease_count: 4,
                active_symbol_count: 2,
                opend_subscribed_count: 2,
                pending_unsubscribe_count: 1,
                subscribe_failed_count: 0,
                unsubscribe_failed_count: 0,
            },
            order_book_policy: moo::OrderBookPolicyStats::default(),
            ticker_policy: moo::TickerPolicyStats::default(),
            kline_policy: moo::KlinePolicyStats::default(),
            timeline_policy: moo::TimelinePolicyStats::default(),
            startup_feed: moo::daemon::service::StartupFeedStatus::NotRun,
            diagnostics: moo::daemon::DaemonDiagnosticsStatus {
                startup_feed_force_fail: false,
                core_symbols: Vec::new(),
                watchlist_group_configured: false,
                ..Default::default()
            },
            last_refresh: moo::daemon::service::RefreshStatus::NotRun,
            rate_limit_status: vec![],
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

// --- StartupFeedForceFail config tests ---

#[test]
fn startup_feed_force_fail_default_disabled() {
    let config = DaemonRuntimeConfig::default();
    assert!(
        !config.startup_feed_force_fail,
        "diagnostic flag must default to false"
    );
}

#[test]
fn startup_feed_force_fail_parses_from_env() {
    std::env::set_var("MOO_STARTUP_FEED_FORCE_FAIL", "1");
    let config = DaemonRuntimeConfig::from_env().unwrap();
    assert!(config.startup_feed_force_fail);

    std::env::set_var("MOO_STARTUP_FEED_FORCE_FAIL", "true");
    let config_2 = DaemonRuntimeConfig::from_env().unwrap();
    assert!(config_2.startup_feed_force_fail);

    std::env::set_var("MOO_STARTUP_FEED_FORCE_FAIL", "0");
    let config_3 = DaemonRuntimeConfig::from_env().unwrap();
    assert!(!config_3.startup_feed_force_fail);

    std::env::set_var("MOO_STARTUP_FEED_FORCE_FAIL", "false");
    let config_4 = DaemonRuntimeConfig::from_env().unwrap();
    assert!(!config_4.startup_feed_force_fail);

    // Clean up to avoid interfering with other tests
    std::env::remove_var("MOO_STARTUP_FEED_FORCE_FAIL");
}

#[test]
fn core_symbols_parse_trim_deduplicate_and_empty_override() {
    let parsed = moo::config::parse_core_symbols([" US.SPY ", "US.QQQ", "US.SPY"]).unwrap();
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0], Security::new(Market::Us, "SPY"));
    assert!(moo::config::parse_core_symbols(std::iter::empty())
        .unwrap()
        .is_empty());
}

#[test]
fn core_symbols_reject_invalid_entries() {
    for value in ["SPY", "XX.SPY", "US."] {
        assert!(moo::config::parse_core_symbols([value]).is_err(), "{value}");
    }
}

#[test]
fn daemon_runtime_config_does_not_read_core_symbols_env() {
    let _guard = env_lock();
    std::env::set_var("MOO_CORE_SYMBOLS", "invalid-value-that-runtime-must-ignore");
    assert!(DaemonRuntimeConfig::from_env().is_ok());
    std::env::remove_var("MOO_CORE_SYMBOLS");
}

#[tokio::test]
async fn core_and_session_ownership_share_one_effective_subscription() {
    let client = Arc::new(FakeQuoteClient::default());
    let service = DaemonService::with_quote_client(
        client.clone(),
        "/tmp/core-owner-test.json",
        Duration::ZERO,
    );
    let spy = Security::new(Market::Us, "SPY");
    service
        .register_core_symbols(std::slice::from_ref(&spy))
        .await
        .unwrap();
    service
        .ensure_symbol_feeds_for(
            FeedLeaseOwner::session(SubscriberId(42)),
            spy.clone(),
            vec![MarketDataFeed::BasicQuote],
        )
        .await
        .unwrap();
    assert_eq!(client.subscribe_call_count().await, 1);
    service
        .release_symbol_feeds_for(
            FeedLeaseOwner::session(SubscriberId(42)),
            spy.clone(),
            vec![MarketDataFeed::BasicQuote],
        )
        .await
        .unwrap();
    assert!(
        service.symbol_view(spy).await.feed_status.basic_quote != moo::FeedDataStatus::NotRequested
    );
}
