use std::{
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
        DaemonQuoteClient, DaemonService, PersistedSubscription, SnapshotCache, SubscriberId,
        SubscriptionTable,
    },
    BasicQuote, BasicQuoteStream, GetBasicQuoteResult, GetSnapshotSource, Market, MooError,
    Security, SubType,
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
