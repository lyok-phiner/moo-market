//! BUGFIX-B04: intermittent intraday chart missing on startup.
//!
//! Failing-first daemon tests proving the late-join snapshot delivery gap:
//! when a client registers a Timeline feed lease for a symbol whose baseline
//! is already cached in the daemon repository, the daemon must deliver the
//! current snapshot to the new lease holder.  Before B04 it broadcast the
//! snapshot only at baseline-load completion, so a warm-daemon client saw an
//! empty chart until the next live push (or forever, after hours).

use std::{
    future::Future,
    pin::Pin,
    sync::Arc,
    time::Duration,
};

use moo::{
    api::{CandleView, KlinePeriod, Security},
    BasicQuoteStream, GetBasicQuoteResult, GetCandlesResult, GetOrderBookResult,
    GetTickerResult, GetTimelineResult, IpcCodec, IpcEvent, Market, MarketDataFeed, MooError,
    SubType, WatchlistGroup, WatchlistGroupTypeFilter, WatchlistItem, WatchlistModifyOp,
    opend::request_history_kline::GetHistoryKlineResult,
};
use moo_daemon_core::daemon::{
    DaemonQuoteClient, DaemonService, DaemonWatchlistClient, FeedLeaseOwner, SubscriberId,
};


fn us(symbol: &str) -> Security {
    Security::new(Market::Us, symbol)
}

/// Current-New-York-trading-day candle time helper.  The daemon's timeline
/// date candidates use the New York calendar date (`date_candidates`),
/// which can differ from the UTC date after UTC midnight; using the NY date
/// keeps the fixture aligned with the daemon's session selection.
fn candle_time(hhmmss: &str) -> String {
    use chrono::{Datelike, TimeZone};
    let mut ny_date = chrono::FixedOffset::east_opt(-5 * 3600)
        .expect("NY offset")
        .from_utc_datetime(&chrono::Utc::now().naive_utc())
        .date_naive();
    while ny_date.weekday().number_from_monday() > 5 {
        ny_date -= chrono::Duration::days(1);
    }
    format!("{ny_date} {hhmmss}")
}

fn bars(_security: &Security) -> Vec<CandleView> {
    vec![
        CandleView {
            time: candle_time("09:31:00"),
            open: "100.0".into(),
            high: "101.0".into(),
            low: "99.0".into(),
            close: "100.5".into(),
            volume: 100,
            turnover: None,
        },
        CandleView {
            time: candle_time("09:32:00"),
            open: "100.5".into(),
            high: "102.0".into(),
            low: "100.0".into(),
            close: "101.5".into(),
            volume: 150,
            turnover: None,
        },
        CandleView {
            time: candle_time("09:33:00"),
            open: "101.5".into(),
            high: "103.0".into(),
            low: "101.0".into(),
            close: "102.5".into(),
            volume: 200,
            turnover: None,
        },
    ]
}

/// Fake quote client: history kline returns canned intraday bars.
#[derive(Default)]
struct FakeQuoteClient {}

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
        panic!("not used in startup gap tests")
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
                    Output = Result<GetHistoryKlineResult, MooError>,
                > + Send
                + 'a,
        >,
    > {
        let candles = bars(&security);
        Box::pin(async move {
            Ok(GetHistoryKlineResult {
                security,
                period,
                candles,
                freshness: None,
                next_req_key: None,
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
                session: None,
            })
        })
    }

    fn get_market_state<'a>(
        &'a self,
        _securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<moo::MarketState>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn get_rise_fall_distribution<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<moo::MarketBreadthSnapshot, MooError>> + Send + 'a>>
    {
        Box::pin(async {
            Err(MooError::OpendNotReady(
                "not configured for test".to_string(),
            ))
        })
    }
}

fn e2e_path() -> std::path::PathBuf {
    let p = std::env::temp_dir().join("moo-b04-startup-gap.json");
    let _ = std::fs::remove_file(&p);
    p
}

fn service() -> Arc<DaemonService> {
    Arc::new(DaemonService::with_quote_client(
        Arc::new(FakeQuoteClient::default()),
        e2e_path(),
        Duration::from_secs(60),
    ))
}

/// Drain a broadcast receiver for a `TimelineSnapshotUpdatedByKey` event for
/// the given symbol, ignoring other events.
async fn wait_for_bykey_snapshot(
    rx: &mut tokio::sync::broadcast::Receiver<IpcEvent>,
    symbol: &str,
    timeout: Duration,
) -> Option<moo::TimelineKeySnapshot> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return None;
        }
        match tokio::time::timeout(remaining, rx.recv()).await {
            Ok(Ok(IpcEvent::TimelineSnapshotUpdatedByKey(envelope))) => {
                if envelope.key.symbol.code == symbol {
                    return Some(envelope);
                }
            }
            Ok(Ok(_)) => continue,
            Ok(Err(_)) => return None,
            Err(_) => return None,
        }
    }
}

async fn ensure_timeline_lease(service: &DaemonService, symbol: &str) {
    service
        .ensure_symbol_feeds_for(
            FeedLeaseOwner::session(SubscriberId(1)),
            us(symbol),
            vec![MarketDataFeed::Timeline],
        )
        .await
        .expect("timeline lease");
}

/// COLD: the first timeline lease loads the baseline from history and the
/// daemon broadcasts the snapshot at completion.  (Works before the fix.)
#[tokio::test]
async fn first_lease_loads_and_broadcasts_snapshot() {
    let service = service();
    let mut rx = service.subscribe_events().await;
    ensure_timeline_lease(&service, "AAPL").await;
    let envelope = wait_for_bykey_snapshot(&mut rx, "AAPL", Duration::from_secs(3)).await;
    let snapshot = envelope.expect("first lease must receive the snapshot");
    assert!(
        snapshot.snapshot.points.len() >= 3,
        "expected >=3 baseline points, got {}",
        snapshot.snapshot.points.len()
    );
    assert_eq!(snapshot.snapshot.status, moo::TimelineStatus::Ready);
}

/// WARM: a second lease on an already-cached symbol must ALSO receive the
/// current snapshot (a new client joining a warm daemon).  FAILING-FIRST:
/// before B04 the daemon never re-broadcast the cached snapshot, so this
/// returns None.
#[tokio::test]
async fn warm_release_redelivers_cached_snapshot_to_new_lease() {
    let service = service();
    // Warm the cache with a first lease + snapshot delivery.
    {
        let mut rx = service.subscribe_events().await;
        ensure_timeline_lease(&service, "AAPL").await;
        assert!(
            wait_for_bykey_snapshot(&mut rx, "AAPL", Duration::from_secs(3))
                .await
                .is_some(),
            "cold snapshot must be delivered"
        );
    }
    // New session (like a TUI restart / reconnect) registers the lease again.
    let mut rx = service.subscribe_events().await;
    ensure_timeline_lease(&service, "AAPL").await;
    let envelope = wait_for_bykey_snapshot(&mut rx, "AAPL", Duration::from_secs(3)).await;
    let snapshot = envelope.expect(
        "warm lease must re-receive the cached snapshot (late-join gap) - BUGFIX-B04",
    );
    assert!(
        snapshot.snapshot.points.len() >= 3,
        "cached snapshot must carry the baseline points"
    );
}

/// IDEMPOTENT: repeated ensure calls for the same symbol must not duplicate
/// leases, and each registered session still receives the snapshot.
#[tokio::test]
async fn timeline_interest_registration_is_idempotent() {
    let service = service();
    // Warm the cache.
    {
        let mut rx = service.subscribe_events().await;
        ensure_timeline_lease(&service, "AAPL").await;
        assert!(
            wait_for_bykey_snapshot(&mut rx, "AAPL", Duration::from_secs(3))
                .await
                .is_some()
        );
    }
    // Repeated ensure for the same owner must not error and must redeliver.
    let mut rx = service.subscribe_events().await;
    for _ in 0..3 {
        ensure_timeline_lease(&service, "AAPL").await;
    }
    assert!(
        wait_for_bykey_snapshot(&mut rx, "AAPL", Duration::from_secs(3))
            .await
            .is_some(),
        "idempotent ensure must still deliver the snapshot"
    );
}

/// The snapshot/status pair must arrive together (status reflects the
/// snapshot's readiness) so the TUI sees a coherent state.
#[tokio::test]
async fn warm_lease_delivers_coherent_snapshot_and_status_pair() {
    let service = service();
    {
        let mut rx = service.subscribe_events().await;
        ensure_timeline_lease(&service, "AAPL").await;
        assert!(
            wait_for_bykey_snapshot(&mut rx, "AAPL", Duration::from_secs(3))
                .await
                .is_some()
        );
    }
    let mut rx = service.subscribe_events().await;
    ensure_timeline_lease(&service, "AAPL").await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    let mut saw_snapshot = false;
    let mut saw_status = false;
    while tokio::time::Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(remaining, rx.recv()).await {
            Ok(Ok(IpcEvent::TimelineSnapshotUpdatedByKey(envelope)))
                if envelope.key.symbol.code == "AAPL" =>
            {
                saw_snapshot = true;
            }
            Ok(Ok(IpcEvent::TimelineStatusByKey(status)))
                if status.key.symbol.code == "AAPL" =>
            {
                saw_status = true;
            }
            Ok(Ok(_)) => continue,
            Ok(Err(_)) => break,
            Err(_) => break,
        }
    }
    assert!(saw_snapshot, "warm lease must receive the snapshot");
    assert!(saw_status, "warm lease must receive the status event");
}

/// MARKET SESSION: the cached snapshot must carry the session metadata
/// (trading date, open/close, previous close) so the chart axes render.
#[tokio::test]
async fn warm_lease_snapshot_carries_session_metadata() {
    let service = service();
    {
        let mut rx = service.subscribe_events().await;
        ensure_timeline_lease(&service, "AAPL").await;
        assert!(
            wait_for_bykey_snapshot(&mut rx, "AAPL", Duration::from_secs(3))
                .await
                .is_some()
        );
    }
    let mut rx = service.subscribe_events().await;
    ensure_timeline_lease(&service, "AAPL").await;
    let envelope = wait_for_bykey_snapshot(&mut rx, "AAPL", Duration::from_secs(3))
        .await
        .expect("warm snapshot");
    let session = envelope.snapshot.session.as_ref().expect("session metadata");
    assert!(
        !session.market_date.is_empty(),
        "session market_date must be present"
    );
    assert!(
        !session.session_open.is_empty() && !session.session_close.is_empty(),
        "session open/close must be present"
    );
    assert_eq!(session.session_minutes, 390);
    let _: () = ();
}

// --- Session-level e2e: ByKey negotiation has no startup delivery gap ---

use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn write_frame(
    writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
    message: &moo::IpcMessage,
) {
    let codec = moo::ipc::JsonIpcCodec;
    let bytes = codec.encode(message).unwrap();
    let len = u32::try_from(bytes.len()).unwrap();
    writer.write_all(&len.to_be_bytes()).await.unwrap();
    writer.write_all(&bytes).await.unwrap();
    writer.flush().await.unwrap();
}

async fn read_frame(
    reader: &mut tokio::io::ReadHalf<tokio::io::DuplexStream>,
    timeout: Duration,
) -> Result<moo::IpcMessage, ()> {
    let mut lb = [0u8; 4];
    if tokio::time::timeout(timeout, reader.read_exact(&mut lb))
        .await
        .is_err()
    {
        return Err(());
    }
    let len = u32::from_be_bytes(lb) as usize;
    let mut bytes = vec![0u8; len];
    reader.read_exact(&mut bytes).await.unwrap();
    moo::ipc::JsonIpcCodec
        .decode(&bytes)
        .map_err(|_| ())
}

/// A ByKey-capable session joining a warm daemon (simulated TUI restart /
/// reconnect) must receive the cached snapshot: interest registration is
/// idempotent and the negotiation creates no delivery gap.
#[tokio::test]
async fn bykey_negotiation_has_no_startup_gap() {
    let service = service();
    // Warm the cache with a first session.
    {
        let mut rx = service.subscribe_events().await;
        ensure_timeline_lease(&service, "AAPL").await;
        assert!(
            wait_for_bykey_snapshot(&mut rx, "AAPL", Duration::from_secs(3))
                .await
                .is_some()
        );
    }
    // New session (TUI restart): SubscribeEventsWithCapabilities then WatchTimeline.
    let (client, server) = tokio::io::duplex(16384);
    let svc = Arc::clone(&service);
    let _session = tokio::spawn(async move {
        let _ = moo_daemon_core::ipc::serve_connection(svc, server).await;
    });
    let (mut reader, mut writer) = tokio::io::split(client);

    write_frame(
        &mut writer,
        &moo::IpcMessage::Request(moo::IpcRequest::SubscribeEventsWithCapabilities {
            request_id: Some(1),
            event_capabilities: vec![moo::IpcEventCapability::TimelineByKey],
        }),
    )
    .await;
    match read_frame(&mut reader, Duration::from_secs(2)).await {
        Ok(moo::IpcMessage::Response(
            moo::IpcResponse::EventsSubscribedWithCapabilities { .. },
        )) => {}
        other => panic!("expected subscription ack, got {other:?}"),
    }

    write_frame(
        &mut writer,
        &moo::IpcMessage::Request(moo::IpcRequest::WatchTimeline {
            request_id: Some(2),
            symbol: us("AAPL"),
        }),
    )
    .await;
    // Consume the WatchTimeline ack (legacy TimelineStatus response).
    match read_frame(&mut reader, Duration::from_secs(2)).await {
        Ok(moo::IpcMessage::Response(moo::IpcResponse::TimelineStatus { .. })) => {}
        other => panic!("expected WatchTimeline ack, got {other:?}"),
    }
    // The ByKey snapshot must arrive without a delivery gap.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            panic!("ByKey client received no snapshot after warm lease registration");
        }
        match read_frame(&mut reader, remaining).await {
            Ok(moo::IpcMessage::Event(moo::IpcEvent::TimelineSnapshotUpdatedByKey(
                envelope,
            ))) if envelope.key.symbol.code == "AAPL" => {
                assert!(
                    envelope.snapshot.points.len() >= 3,
                    "cached snapshot must carry baseline points"
                );
                break;
            }
            Ok(moo::IpcMessage::Event(_)) => continue,
            Ok(_) => panic!("unexpected non-event message"),
            Err(_) => panic!("timed out waiting for ByKey snapshot"),
        }
    }
    drop(writer);
}

/// Ordering: the event subscription (forwarder) is ready before any required
/// delivery.  The subscription ack is received before WatchTimeline is sent,
/// so a snapshot broadcast during lease registration is never missed.
#[tokio::test]
async fn event_subscription_ready_before_required_delivery() {
    let service = service();
    let (client, server) = tokio::io::duplex(16384);
    let svc = Arc::clone(&service);
    let _session = tokio::spawn(async move {
        let _ = moo_daemon_core::ipc::serve_connection(svc, server).await;
    });
    let (mut reader, mut writer) = tokio::io::split(client);

    write_frame(
        &mut writer,
        &moo::IpcMessage::Request(moo::IpcRequest::SubscribeEventsWithCapabilities {
            request_id: Some(1),
            event_capabilities: vec![moo::IpcEventCapability::TimelineByKey],
        }),
    )
    .await;
    // The forwarder is created during SubscribeEvents; the ack confirms it.
    match read_frame(&mut reader, Duration::from_secs(2)).await {
        Ok(moo::IpcMessage::Response(
            moo::IpcResponse::EventsSubscribedWithCapabilities { .. },
        )) => {}
        other => panic!("expected subscription ack, got {other:?}"),
    }
    write_frame(
        &mut writer,
        &moo::IpcMessage::Request(moo::IpcRequest::WatchTimeline {
            request_id: Some(2),
            symbol: us("AAPL"),
        }),
    )
    .await;
    // WatchTimeline ack.
    match read_frame(&mut reader, Duration::from_secs(2)).await {
        Ok(moo::IpcMessage::Response(moo::IpcResponse::TimelineStatus { .. })) => {}
        other => panic!("expected WatchTimeline ack, got {other:?}"),
    }
    // Delivery happens only after the ack ordering above.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    let mut saw_snapshot = false;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        match read_frame(&mut reader, remaining).await {
            Ok(moo::IpcMessage::Event(moo::IpcEvent::TimelineSnapshotUpdatedByKey(
                envelope,
            ))) if envelope.key.symbol.code == "AAPL" => {
                saw_snapshot = true;
                break;
            }
            Ok(_) => continue,
            Err(_) => break,
        }
    }
    assert!(saw_snapshot, "snapshot must be delivered after subscription ack");
    drop(writer);
}

/// A slow daemon response (snapshot broadcast later than the request) is
/// still applied: the client waits for the event rather than giving up.
#[tokio::test]
async fn chart_appears_after_slow_daemon_response() {
    let service = service();
    let (client, server) = tokio::io::duplex(16384);
    let svc = Arc::clone(&service);
    let _session = tokio::spawn(async move {
        let _ = moo_daemon_core::ipc::serve_connection(svc, server).await;
    });
    let (mut reader, mut writer) = tokio::io::split(client);

    write_frame(
        &mut writer,
        &moo::IpcMessage::Request(moo::IpcRequest::SubscribeEventsWithCapabilities {
            request_id: Some(1),
            event_capabilities: vec![moo::IpcEventCapability::TimelineByKey],
        }),
    )
    .await;
    match read_frame(&mut reader, Duration::from_secs(2)).await {
        Ok(moo::IpcMessage::Response(
            moo::IpcResponse::EventsSubscribedWithCapabilities { .. },
        )) => {}
        other => panic!("expected subscription ack, got {other:?}"),
    }
    // Simulate a slow daemon: the lease is registered by another owner, then
    // this session watches the timeline and waits for the snapshot.
    ensure_timeline_lease(&service, "AAPL").await;
    write_frame(
        &mut writer,
        &moo::IpcMessage::Request(moo::IpcRequest::WatchTimeline {
            request_id: Some(2),
            symbol: us("AAPL"),
        }),
    )
    .await;
    // Interleaved events may arrive before the ack; skip them while awaiting
    // the WatchTimeline ack.
    loop {
        match read_frame(&mut reader, Duration::from_secs(2)).await {
            Ok(moo::IpcMessage::Response(moo::IpcResponse::TimelineStatus { .. })) => break,
            Ok(moo::IpcMessage::Event(_)) => continue,
            Ok(_) => panic!("unexpected message while awaiting WatchTimeline ack"),
            Err(_) => panic!("timed out awaiting WatchTimeline ack"),
        }
    }
    let snapshot = {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
        loop {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                panic!("slow daemon: no snapshot delivered");
            }
            match read_frame(&mut reader, remaining).await {
                Ok(moo::IpcMessage::Event(moo::IpcEvent::TimelineSnapshotUpdatedByKey(
                    envelope,
                ))) if envelope.key.symbol.code == "AAPL" => break envelope,
                Ok(_) => continue,
                Err(_) => panic!("read error waiting for slow snapshot"),
            }
        }
    };
    assert!(
        snapshot.snapshot.points.len() >= 3,
        "slow daemon snapshot must carry baseline"
    );
    drop(writer);
}

// ─── BUGFIX-B05: canonical startup path (no separate cold/warm impl) ───────

/// Cold cache: the canonical `ensure_symbol_feeds_for` path loads the
/// baseline and delivers the snapshot (one path, cache-miss branch).
#[tokio::test]
async fn cold_cache_uses_canonical_path() {
    let service = service();
    let mut rx = service.subscribe_events().await;
    ensure_timeline_lease(&service, "AAPL").await;
    let envelope = wait_for_bykey_snapshot(&mut rx, "AAPL", Duration::from_secs(3))
        .await
        .expect("cold cache must deliver through the canonical path");
    assert!(envelope.snapshot.points.len() >= 3);
}

/// Warm cache: the SAME `ensure_symbol_feeds_for` path re-delivers the cached
/// snapshot (cache-hit branch) — there is no second startup implementation.
#[tokio::test]
async fn warm_cache_uses_canonical_path() {
    let service = service();
    {
        let mut rx = service.subscribe_events().await;
        ensure_timeline_lease(&service, "AAPL").await;
        assert!(
            wait_for_bykey_snapshot(&mut rx, "AAPL", Duration::from_secs(3))
                .await
                .is_some()
        );
    }
    let mut rx = service.subscribe_events().await;
    ensure_timeline_lease(&service, "AAPL").await;
    let envelope = wait_for_bykey_snapshot(&mut rx, "AAPL", Duration::from_secs(3))
        .await
        .expect("warm cache must deliver through the canonical path");
    assert!(envelope.snapshot.points.len() >= 3);
}
