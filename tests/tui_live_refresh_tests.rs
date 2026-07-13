use std::{
    collections::HashMap,
    fs,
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
    daemon::{DaemonQuoteClient, DaemonWatchlistClient},
    BasicQuote, BasicQuoteStream, DaemonService, GetBasicQuoteResult, GetCandlesResult,
    GetMarketSnapshotResult, GetOrderBookResult, GetTickerResult, GetTimelineResult, IpcEvent,
    KlinePeriod, Market, MarketDataFeed, MooError, Security, SubType, WatchlistGroup,
    WatchlistGroupTypeFilter, WatchlistItem, WatchlistModifyOp,
};

#[derive(Default)]
struct FakeQuoteClient {
    subscribe_calls: Mutex<Vec<(Vec<Security>, Vec<SubType>)>>,
    unsubscribe_calls: Mutex<Vec<(Vec<Security>, Vec<SubType>)>>,
    get_results: Mutex<HashMap<Security, BasicQuote>>,
    push_stream_calls: AtomicUsize,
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
        self.push_stream_calls.fetch_add(1, Ordering::SeqCst);
        panic!("push stream is not used by these tests")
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
                .map(|security| GetBasicQuoteResult {
                    quote: quotes.get(&security).cloned(),
                    security,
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
                .map(|security| GetMarketSnapshotResult {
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
        _security: Security,
        _period: KlinePeriod,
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
        Box::pin(async { Err(MooError::OpendNotReady("not configured".to_string())) })
    }

    fn get_market_state<'a>(
        &'a self,
        _securities: Vec<Security>,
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

fn service() -> DaemonService {
    let path = temp_file_path("subscriptions.json");
    DaemonService::with_quote_client(
        Arc::new(FakeQuoteClient::default()),
        path,
        Duration::from_secs(60),
    )
}

fn temp_file_path(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    std::env::temp_dir().join(format!(
        "moo-phase282-{}-{nanos}-{name}",
        std::process::id()
    ))
}

fn us_aapl() -> Security {
    Security::new(Market::Us, "AAPL")
}

fn quote(price: f64, update_time: &str) -> BasicQuote {
    BasicQuote {
        security: us_aapl(),
        name: Some("AAPL".to_string()),
        is_suspended: false,
        cur_price: price,
        last_close_price: 100.0,
        open_price: 100.0,
        high_price: price + 1.0,
        low_price: price - 1.0,
        volume: price as i64 * 100,
        turnover: price * 1000.0,
        turnover_rate: 0.1,
        amplitude: 0.2,
        update_time: Some(update_time.to_string()),
        update_timestamp: Some(1.0),
    }
}

#[tokio::test]
async fn quote_push_updates_daemon_cache() {
    let service = service();
    service
        .ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::BasicQuote])
        .await
        .unwrap();
    service.update_snapshot(quote(101.0, "t1")).await;
    service.update_snapshot(quote(102.0, "t2")).await;
    let snapshot = service.snapshot(&us_aapl()).await.expect("snapshot");
    assert_eq!(snapshot.cur_price, 102.0);
    assert_eq!(snapshot.update_time.as_deref(), Some("t2"));
}

#[tokio::test]
async fn quote_push_is_broadcast_to_tui_subscriber() {
    let service = service();
    let mut events = service.subscribe_events().await;
    service
        .ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::BasicQuote])
        .await
        .unwrap();
    service.update_snapshot(quote(103.0, "t3")).await;
    let view = service.symbol_view(us_aapl()).await;
    service
        .broadcast_event(IpcEvent::SymbolViewUpdated(view))
        .await;
    let event = tokio::time::timeout(std::time::Duration::from_secs(1), events.recv())
        .await
        .expect("event timeout")
        .expect("event");
    match event {
        IpcEvent::SymbolViewUpdated(view) => {
            assert_eq!(view.symbol, us_aapl());
            assert_eq!(
                view.quote.unwrap().last_price.as_deref(),
                Some("103.000000")
            );
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[test]
fn launcher_passes_matching_socket_to_daemon_and_tui() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let script = repo.join("scripts/run-tui.sh");
    let source = fs::read_to_string(script).expect("read script");
    assert!(source.contains("export MOO_IPC_SOCKET_PATH"));
    assert!(source.contains("\"$TUI_BIN\" --socket \"$MOO_IPC_SOCKET_PATH\""));
    assert!(source.contains("\"$DAEMON_BIN\" >\"$MOO_DEV_DAEMON_LOG\""));
}

#[tokio::test]
async fn daemon_retains_subscription_for_connected_tui_session() {
    let service = service();
    let lease = service.subscribe_basic(us_aapl()).await.unwrap();
    assert_eq!(service.status().await.subscriber_count, 1);
    assert_eq!(service.status().await.subscription_count, 1);
    assert_eq!(
        service.subscribers_for(&us_aapl(), SubType::Basic).await,
        vec![lease.subscriber_id]
    );
}

#[tokio::test]
async fn disconnect_removes_session_without_removing_other_subscriber_interest() {
    let service = service();
    let first = service.subscribe_basic(us_aapl()).await.unwrap();
    let second = service.subscribe_basic(us_aapl()).await.unwrap();
    assert_eq!(service.status().await.subscriber_count, 2);
    service
        .remove_subscriber(first.subscriber_id)
        .await
        .unwrap();
    assert_eq!(service.status().await.subscriber_count, 1);
    assert_eq!(
        service.subscribers_for(&us_aapl(), SubType::Basic).await,
        vec![second.subscriber_id]
    );
}
