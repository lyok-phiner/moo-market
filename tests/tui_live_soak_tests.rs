use std::{
    collections::HashMap,
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};

use tokio::sync::Mutex;

use moo::{
    daemon::{DaemonQuoteClient, DaemonService, DaemonWatchlistClient, SubscriberId},
    BasicQuote, GetBasicQuoteResult, GetCandlesResult, GetMarketSnapshotResult, GetOrderBookResult,
    GetTickerResult, GetTimelineResult, IpcEvent, KlinePeriod, Market, MarketDataFeed, MooError,
    Security, SubType, WatchlistGroup, WatchlistGroupTypeFilter, WatchlistItem, WatchlistModifyOp,
};

#[derive(Default)]
struct FakeClient {
    subscribe_calls: Mutex<Vec<(Vec<Security>, Vec<SubType>)>>,
    unsubscribe_calls: Mutex<Vec<(Vec<Security>, Vec<SubType>)>>,
    get_results: Mutex<HashMap<Security, BasicQuote>>,
    push_stream_calls: AtomicUsize,
}

impl DaemonWatchlistClient for FakeClient {
    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn get_user_security_groups_by_type<'a>(
        &'a self,
        _: WatchlistGroupTypeFilter,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn get_user_securities<'a>(
        &'a self,
        _: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn modify_user_security<'a>(
        &'a self,
        _: &'a str,
        _: WatchlistModifyOp,
        _: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
    }
}

impl DaemonQuoteClient for FakeClient {
    fn subscribe_push_stream(&self) -> moo::BasicQuoteStream {
        self.push_stream_calls.fetch_add(1, Ordering::SeqCst);
        panic!("push stream not used")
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
            Ok(())
        })
    }
    fn get_basic_quote<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetBasicQuoteResult>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            let quotes = self.get_results.lock().await;
            Ok(securities
                .into_iter()
                .map(|s| GetBasicQuoteResult {
                    quote: quotes.get(&s).cloned(),
                    security: s,
                })
                .collect())
        })
    }
    fn get_market_snapshot<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetMarketSnapshotResult>, MooError>> + Send + 'a>>
    {
        Box::pin(async move {
            Ok(securities
                .into_iter()
                .map(|s| GetMarketSnapshotResult {
                    security: s,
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
                .map(|s| GetOrderBookResult {
                    security: s,
                    snapshot: None,
                })
                .collect())
        })
    }
    fn get_ticker<'a>(
        &'a self,
        security: Security,
        _: i32,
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
        _: i32,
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
        _: Security,
        _: KlinePeriod,
        _: &'a str,
        _: &'a str,
        _: i32,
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
        Box::pin(async { Err(MooError::OpendNotReady("not configured".to_string())) })
    }
    fn get_market_state<'a>(
        &'a self,
        _: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<moo::MarketState>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(Vec::new()) })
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

fn temp_path(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    std::env::temp_dir().join(format!(
        "moo-phase288-{}-{nanos}-{name}",
        std::process::id()
    ))
}

fn us_aapl() -> Security {
    Security::new(Market::Us, "AAPL")
}

fn us_nvda() -> Security {
    Security::new(Market::Us, "NVDA")
}

fn service(path: &std::path::Path) -> DaemonService {
    DaemonService::with_quote_client(
        Arc::new(FakeClient::default()),
        path.to_path_buf(),
        Duration::from_secs(60),
    )
}

fn quote(price: f64) -> BasicQuote {
    BasicQuote {
        security: us_aapl(),
        name: None,
        is_suspended: false,
        cur_price: price,
        last_close_price: 100.0,
        open_price: 100.0,
        high_price: price + 1.0,
        low_price: price - 1.0,
        volume: 1000,
        turnover: 100000.0,
        turnover_rate: 0.5,
        amplitude: 2.0,
        update_time: None,
        update_timestamp: None,
    }
}

/// Repeatedly connect, ensure feeds, and disconnect. Verifies subscriber_count returns to 0.
#[tokio::test]
async fn soak_20_connect_ensure_disconnect_cycles_subscriber_count_does_not_grow() {
    let path = temp_path("soak-subscriber.json");
    let svc = service(&path);
    let cycles = 20;

    assert_eq!(svc.status().await.subscriber_count, 0);

    for i in 0..cycles {
        let lease = svc.subscribe_basic(us_aapl()).await.unwrap();
        svc.ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::BasicQuote])
            .await
            .unwrap();
        let mid = svc.status().await;
        assert!(
            mid.subscriber_count >= 1,
            "cycle={i}: subscriber_count >= 1"
        );
        assert!(
            mid.subscription_count >= 1,
            "cycle={i}: subscription_count >= 1"
        );
        svc.remove_subscriber(lease.subscriber_id).await.unwrap();
        let after = svc.status().await;
        assert_eq!(
            after.subscriber_count, 0,
            "cycle={i}: subscriber_count returns to 0"
        );
    }

    let final_status = svc.status().await;
    assert_eq!(final_status.subscriber_count, 0);
    assert_eq!(
        final_status.subscription_count, 0,
        "subscription_count should return to 0"
    );
    let _ = std::fs::remove_file(&path);
}

/// Repeatedly ensure/release feeds for 2 symbols. Verifies active_lease_count returns to 0.
#[tokio::test]
async fn soak_10_ensure_release_cycles_lease_count_returns_to_zero() {
    let path = temp_path("soak-lease.json");
    let svc = Arc::new(service(&path));
    let cycles = 10;
    use moo::daemon::feed_lease::FeedLeaseOwner;

    for i in 0..cycles {
        let owner = FeedLeaseOwner::session(SubscriberId((i + 1) as u64));
        svc.ensure_symbol_feeds_for(owner, us_aapl(), vec![MarketDataFeed::BasicQuote])
            .await
            .unwrap();
        svc.ensure_symbol_feeds_for(owner, us_nvda(), vec![MarketDataFeed::BasicQuote])
            .await
            .unwrap();
        svc.release_symbol_feeds_for(owner, us_aapl(), vec![MarketDataFeed::BasicQuote])
            .await
            .unwrap();
        svc.release_symbol_feeds_for(owner, us_nvda(), vec![MarketDataFeed::BasicQuote])
            .await
            .unwrap();
    }

    let status = svc.status().await;
    assert_eq!(status.basic_quote_policy.active_lease_count, 0);
    assert_eq!(status.basic_quote_policy.active_symbol_count, 0);
    let _ = std::fs::remove_file(&path);
}

/// Push multiple quotes and verify broadcast subscribers receive events.
#[tokio::test]
async fn soak_50_event_push_cycles_subscriber_receives_events() {
    let path = temp_path("soak-events.json");
    let svc = service(&path);
    let mut events = svc.subscribe_events().await;
    svc.ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::BasicQuote])
        .await
        .unwrap();

    let mut received = 0usize;
    for i in 0..50 {
        svc.update_snapshot(quote(i as f64 + 100.0)).await;
        let view = svc.symbol_view(us_aapl()).await;
        svc.broadcast_event(IpcEvent::SymbolViewUpdated(view)).await;
        match tokio::time::timeout(Duration::from_millis(500), events.recv()).await {
            Ok(Ok(_)) => received += 1,
            Ok(Err(_)) => break,
            Err(_) => {}
        }
    }
    assert!(received > 0, "should receive at least one event");
    let _ = std::fs::remove_file(&path);
}

/// Two independent subscribers should not interfere with each other.
#[tokio::test]
async fn soak_two_subscribers_cycle_independently() {
    let path = temp_path("soak-two-subs.json");
    let svc = service(&path);

    let sub1 = svc.subscribe_basic(us_aapl()).await.unwrap();
    let sub2 = svc.subscribe_basic(us_aapl()).await.unwrap();
    assert_eq!(svc.status().await.subscriber_count, 2);

    svc.remove_subscriber(sub1.subscriber_id).await.unwrap();
    assert_eq!(svc.status().await.subscriber_count, 1);

    let sub3 = svc.subscribe_basic(us_nvda()).await.unwrap();
    assert_eq!(svc.status().await.subscriber_count, 2);

    svc.remove_subscriber(sub2.subscriber_id).await.unwrap();
    assert_eq!(svc.status().await.subscriber_count, 1);

    svc.remove_subscriber(sub3.subscriber_id).await.unwrap();
    assert_eq!(svc.status().await.subscriber_count, 0);

    let _ = std::fs::remove_file(&path);
}
