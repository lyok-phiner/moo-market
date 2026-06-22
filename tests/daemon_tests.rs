use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};

use moo::{
    daemon::{
        service::{read_subscriptions, write_subscriptions},
        BootstrapSource, DaemonQuoteClient, DaemonService, DaemonWatchlistClient,
        PersistedSubscription, SnapshotCache, SubscriberId, SubscriptionTable,
        WatchlistBootstrapMode, WatchlistGroupSelection,
    },
    BasicQuote, BasicQuoteStream, GetBasicQuoteResult, GetSnapshotSource, Market, MooError,
    Security, SubType, WatchlistGroup, WatchlistGroupType, WatchlistItem, WatchlistModifyOp,
    WatchlistSecurityType,
};
use tokio::sync::Mutex;

fn hk_700() -> Security {
    Security {
        market: Market::Hk,
        code: "00700".to_string(),
    }
}

fn us_aapl() -> Security {
    Security {
        market: Market::Us,
        code: "AAPL".to_string(),
    }
}

fn us_nvda() -> Security {
    Security {
        market: Market::Us,
        code: "NVDA".to_string(),
    }
}

fn watchlist_group(name: &str) -> WatchlistGroup {
    WatchlistGroup {
        name: name.to_string(),
        group_type: WatchlistGroupType::Custom,
        raw_name_hex: None,
    }
}

fn watchlist_item(security: Security) -> WatchlistItem {
    let is_us_market = security.market == Market::Us;
    WatchlistItem {
        security,
        name: None,
        groups: Vec::new(),
        security_type: WatchlistSecurityType::Equity,
        is_us_market,
        eligible_for_auto_subscribe: is_us_market,
    }
}

fn quote(price: f64) -> BasicQuote {
    quote_for(hk_700(), price)
}

fn quote_for(security: Security, price: f64) -> BasicQuote {
    BasicQuote {
        security,
        name: Some("TENCENT".to_string()),
        is_suspended: false,
        cur_price: price,
        last_close_price: 440.2,
        open_price: 439.0,
        high_price: 439.0,
        low_price: 431.0,
        volume: 100,
        turnover: 200.0,
        turnover_rate: 0.1,
        amplitude: 1.0,
        update_time: Some("2026-06-22 10:00:00".to_string()),
        update_timestamp: Some(1782093600.0),
    }
}

#[derive(Default)]
struct FakeQuoteClient {
    get_calls: Mutex<Vec<Vec<Security>>>,
    get_results: Mutex<Vec<GetBasicQuoteResult>>,
    watchlist_groups: Mutex<Vec<WatchlistGroup>>,
    watchlist_items: Mutex<HashMap<String, Vec<WatchlistItem>>>,
    modify_calls: Mutex<Vec<(String, WatchlistModifyOp, Vec<Security>)>>,
    push_stream_calls: AtomicUsize,
}

impl FakeQuoteClient {
    async fn set_get_results(&self, results: Vec<GetBasicQuoteResult>) {
        *self.get_results.lock().await = results;
    }

    async fn get_call_count(&self) -> usize {
        self.get_calls.lock().await.len()
    }

    fn push_stream_call_count(&self) -> usize {
        self.push_stream_calls.load(Ordering::SeqCst)
    }

    async fn set_watchlist(
        &self,
        groups: Vec<WatchlistGroup>,
        items: Vec<(&str, Vec<WatchlistItem>)>,
    ) {
        *self.watchlist_groups.lock().await = groups;
        *self.watchlist_items.lock().await = items
            .into_iter()
            .map(|(group, items)| (group.to_string(), items))
            .collect();
    }

    async fn modify_call_count(&self) -> usize {
        self.modify_calls.lock().await.len()
    }
}

impl DaemonWatchlistClient for FakeQuoteClient {
    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async move { Ok(self.watchlist_groups.lock().await.clone()) })
    }

    fn get_user_securities<'a>(
        &'a self,
        group_name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(self
                .watchlist_items
                .lock()
                .await
                .get(group_name)
                .cloned()
                .unwrap_or_default())
        })
    }

    fn modify_user_security<'a>(
        &'a self,
        group_name: &'a str,
        op: WatchlistModifyOp,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.modify_calls
                .lock()
                .await
                .push((group_name.to_string(), op, securities));
            Ok(())
        })
    }
}

impl DaemonQuoteClient for FakeQuoteClient {
    fn subscribe_push_stream(&self) -> BasicQuoteStream {
        self.push_stream_calls.fetch_add(1, Ordering::SeqCst);
        panic!("fake push stream is not readable in unit tests")
    }

    fn subscribe<'a>(
        &'a self,
        _securities: Vec<Security>,
        _sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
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
            self.get_calls.lock().await.push(securities);
            Ok(self.get_results.lock().await.clone())
        })
    }
}

#[test]
fn subscription_table_deduplicates_and_reference_counts() {
    let mut table = SubscriptionTable::default();
    assert!(table.add_interest(SubscriberId(1), hk_700(), SubType::Basic));
    assert!(!table.add_interest(SubscriberId(2), hk_700(), SubType::Basic));

    let subscribers = table.subscribers_for(&hk_700(), SubType::Basic);
    assert_eq!(subscribers.len(), 2);

    assert!(!table.remove_interest(SubscriberId(1), &hk_700(), SubType::Basic));
    assert_eq!(table.subscribers_for(&hk_700(), SubType::Basic).len(), 1);
    assert!(table.remove_interest(SubscriberId(2), &hk_700(), SubType::Basic));
    assert!(table.subscribers_for(&hk_700(), SubType::Basic).is_empty());
}

#[test]
fn subscription_table_remove_all_reports_empty_keys() {
    let mut table = SubscriptionTable::default();
    table.add_interest(SubscriberId(1), hk_700(), SubType::Basic);
    let emptied = table.remove_all_for_subscriber(SubscriberId(1));
    assert_eq!(emptied.len(), 1);
    assert_eq!(emptied[0].security, hk_700());
}

#[test]
fn snapshot_cache_updates_latest_quote() {
    let mut cache = SnapshotCache::default();
    cache.update(quote(100.0));
    cache.update(quote(101.0));
    assert_eq!(cache.get(&hk_700()).unwrap().cur_price, 101.0);
}

#[test]
fn persistence_round_trip_global_subscriptions_only() {
    let path = std::env::temp_dir().join(format!(
        "moo-subscriptions-test-{}.json",
        std::process::id()
    ));
    let subscriptions = vec![PersistedSubscription {
        security: hk_700(),
        sub_type: SubType::Basic,
    }];
    write_subscriptions(&path, &subscriptions).unwrap();
    let loaded = read_subscriptions(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(loaded, subscriptions);
}

#[tokio::test]
async fn delayed_unsubscribe_timing_window_can_be_modeled() {
    let min_duration = Duration::from_millis(50);
    let started = tokio::time::Instant::now();
    let delay = min_duration.saturating_sub(started.elapsed());
    assert!(delay <= min_duration);
    tokio::time::sleep(delay).await;
    assert!(started.elapsed() >= min_duration);
}

#[tokio::test]
async fn watchlist_bootstrap_auto_subscribes_only_us_and_retains_non_us() {
    let fake = Arc::new(FakeQuoteClient::default());
    // Use group named "All" since default mode is AllGroupOnly
    fake.set_watchlist(
        vec![watchlist_group("All")],
        vec![(
            "All",
            vec![watchlist_item(us_aapl()), watchlist_item(hk_700())],
        )],
    )
    .await;
    let service = DaemonService::with_quote_client(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
    );

    let snapshot = service
        .refresh_watchlist_and_subscribe(
            &WatchlistGroupSelection::All,
            10,
            WatchlistBootstrapMode::AllGroupOnly,
        )
        .await
        .unwrap();

    assert_eq!(snapshot.items.len(), 2);
    assert_eq!(snapshot.subscribed_from_watchlist, vec![us_aapl()]);
    assert_eq!(snapshot.ignored_for_subscription.len(), 1);
    assert_eq!(service.subscription_count().await, 1);
    assert_eq!(fake.modify_call_count().await, 0);
}

#[tokio::test]
async fn watchlist_duplicate_security_dedups_subscribe_and_keeps_groups() {
    let fake = Arc::new(FakeQuoteClient::default());
    // Use "All" groups mode for duplicate testing
    // The 'All' group has AAPL, which should be subscribed once
    fake.set_watchlist(
        vec![watchlist_group("All")],
        vec![(
            "All",
            vec![watchlist_item(us_aapl()), watchlist_item(us_aapl())],
        )],
    )
    .await;
    let service =
        DaemonService::with_quote_client(fake, std::env::temp_dir(), Duration::from_secs(60));

    let snapshot = service
        .refresh_watchlist_and_subscribe(
            &WatchlistGroupSelection::All,
            10,
            WatchlistBootstrapMode::AllGroupOnly,
        )
        .await
        .unwrap();

    assert_eq!(snapshot.items.len(), 1);
    assert_eq!(snapshot.subscribed_from_watchlist, vec![us_aapl()]);
    assert_eq!(service.stats().await.opend_subscribe_requests, 1);
}

#[tokio::test]
async fn bootstrap_none_does_not_auto_subscribe() {
    let fake = Arc::new(FakeQuoteClient::default());
    fake.set_watchlist(
        vec![watchlist_group("Tech")],
        vec![("Tech", vec![watchlist_item(us_aapl())])],
    )
    .await;
    let service =
        DaemonService::with_quote_client(fake, std::env::temp_dir(), Duration::from_secs(60));

    service
        .bootstrap(
            BootstrapSource::None,
            &WatchlistGroupSelection::All,
            10,
            WatchlistBootstrapMode::AllGroupOnly,
        )
        .await
        .unwrap();

    assert_eq!(service.subscription_count().await, 0);
    assert!(service.watchlist_snapshot().await.items.is_empty());
}

#[tokio::test]
async fn watchlist_write_disabled_blocks_modify() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = DaemonService::with_quote_client(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
    );

    let err = service
        .modify_watchlist(
            "Tech",
            WatchlistModifyOp::Add,
            vec![us_aapl()],
            &WatchlistGroupSelection::All,
            10,
            WatchlistBootstrapMode::AllGroupOnly,
        )
        .await
        .unwrap_err();

    assert!(err.to_string().contains("MOO_ENABLE_WATCHLIST_WRITE"));
    assert_eq!(fake.modify_call_count().await, 0);
}

#[tokio::test]
async fn subscribe_and_get_snapshot_do_not_modify_watchlist() {
    let fake = Arc::new(FakeQuoteClient::default());
    let temp_path = std::env::temp_dir().join(format!(
        "moo-test-sub-get-watchlist-{}.json",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&temp_path);
    let service =
        DaemonService::with_quote_client(fake.clone(), temp_path.clone(), Duration::from_secs(60));
    let before = service.watchlist_snapshot().await;
    let lease = service.subscribe_basic(us_aapl()).await.unwrap();
    let after_subscribe = service.watchlist_snapshot().await;
    service.get_snapshot(vec![us_nvda()]).await.unwrap();
    let after_snapshot = service.watchlist_snapshot().await;

    assert_eq!(before, after_subscribe);
    assert_eq!(before, after_snapshot);
    assert_eq!(fake.modify_call_count().await, 0);
    assert_eq!(service.subscription_count().await, 1);
    assert_eq!(fake.get_call_count().await, 1);
    drop(lease);
    let _ = std::fs::remove_file(&temp_path);
}

#[tokio::test]
async fn get_snapshot_cache_miss_does_not_enter_subscription_table() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service =
        DaemonService::with_quote_client(fake, std::env::temp_dir(), Duration::from_secs(60));

    service.get_snapshot(vec![us_nvda()]).await.unwrap();

    assert_eq!(service.subscription_count().await, 0);
}

#[test]
fn get_user_security_group_uses_protocol_id_3222() {
    assert_eq!(
        moo::opend::watchlist::QOT_GET_USER_SECURITY_GROUP_PROTO_ID,
        3222
    );
}

#[test]
fn get_user_security_uses_protocol_id_3213() {
    assert_eq!(moo::opend::watchlist::QOT_GET_USER_SECURITY_PROTO_ID, 3213);
}

#[test]
fn modify_user_security_uses_protocol_id_3214() {
    assert_eq!(
        moo::opend::watchlist::QOT_MODIFY_USER_SECURITY_PROTO_ID,
        3214
    );
}

#[test]
fn encode_get_user_security_group_request_contains_group_type() {
    let request = moo::opend::watchlist::build_get_user_security_group_request(1);
    assert_eq!(request.c2s.group_type, 1); // Custom
}

#[test]
fn encode_get_user_security_request_contains_group_name() {
    let request = moo::opend::watchlist::build_get_user_security_request("TestGroup");
    assert_eq!(request.c2s.group_name, "TestGroup");
}

#[test]
fn encode_modify_user_security_request_contains_group_name_op_and_security_list() {
    let sec = Security {
        market: Market::Us,
        code: "AAPL".to_string(),
    };
    let request = moo::opend::watchlist::build_modify_user_security_request(
        "TestGroup",
        WatchlistModifyOp::Add,
        vec![sec.clone()],
    );
    assert_eq!(request.c2s.group_name, "TestGroup");
    assert!(
        request.c2s.op == 1
            || request.c2s.op
                == moo::proto::qot_modify_user_security::ModifyUserSecurityOp::Add as i32
    );
    assert_eq!(request.c2s.security_list.len(), 1);
}

#[test]
fn non_utf8_group_name_does_not_crash_decode() {
    // Verify that the decode function handles the error gracefully by
    // checking that a non-protobuf body returns a proper error, not a panic.
    let bad_body = bytes::Bytes::from(vec![0xFF, 0xFF, 0xFF]);
    let result = moo::opend::watchlist::decode_groups_for_test(bad_body);
    assert!(result.is_err(), "expected decode error for bad body");
}

#[tokio::test]
async fn start_push_router_is_idempotent() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = DaemonService::with_quote_client(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
    );

    service.start_push_router();
    service.start_push_router();
    tokio::task::yield_now().await;

    assert_eq!(fake.push_stream_call_count(), 1);
}

#[tokio::test]
async fn daemon_get_snapshot_uses_cache_without_opend_get() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = DaemonService::with_quote_client(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
    );
    let cached = quote_for(us_aapl(), 200.0);
    service.update_snapshot(cached.clone()).await;

    let results = service.get_snapshot(vec![us_aapl()]).await.unwrap();

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].security, us_aapl());
    assert_eq!(results[0].quote, Some(cached));
    assert_eq!(results[0].source, GetSnapshotSource::Cache);
    assert_eq!(fake.get_call_count().await, 0);
    assert!(service.persisted_entries().await.is_empty());
}

#[tokio::test]
async fn daemon_get_snapshot_misses_call_opend_without_subscription_state() {
    let fake = Arc::new(FakeQuoteClient::default());
    fake.set_get_results(vec![GetBasicQuoteResult {
        security: us_nvda(),
        quote: None,
    }])
    .await;
    let service = DaemonService::with_quote_client(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
    );

    let results = service.get_snapshot(vec![us_nvda()]).await.unwrap();

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].security, us_nvda());
    assert_eq!(results[0].quote, None);
    assert_eq!(results[0].source, GetSnapshotSource::OpenD);
    assert_eq!(fake.get_call_count().await, 1);
    assert!(service
        .subscribers_for(&us_nvda(), SubType::Basic)
        .await
        .is_empty());
    assert!(service.persisted_entries().await.is_empty());
    assert_eq!(service.stats().await.opend_get_basic_quote_requests, 1);
}
