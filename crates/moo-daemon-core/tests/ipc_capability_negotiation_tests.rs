//! BUGFIX-B03: IPC capability negotiation protocol tests.
//!
//! Verifies the daemon-side handshake for `SubscribeEventsWithCapabilities`:
//! - legacy `SubscribeEvents` clients keep receiving the full event stream
//! - `TimelineByKey` capable clients receive only keyed timeline events
//! - non-timeline events (heartbeat) are unaffected by capability filtering
//! - the ack echoes the accepted capability set

use std::{future::Future, pin::Pin, sync::Arc, time::Duration};

use moo::{
    ipc::{IpcCodec, JsonIpcCodec},
    BasicQuoteStream, GetBasicQuoteResult, GetCandlesResult, GetOrderBookResult, GetTickerResult,
    GetTimelineResult, IpcEventCapability, IpcMessage, IpcRequest, IpcResponse, KlinePeriod,
    Market, MooError, Security, SubType, TimelineDatasetKey, TimelineInterval, TimelineKeySnapshot,
    TimelineKeyStatusUpdate, TimelineResetRequired, TimelineSessionScope, TimelineSnapshot,
    TimelineStatus, TimelineStatusUpdate, WatchlistGroup, WatchlistGroupTypeFilter, WatchlistItem,
    WatchlistModifyOp,
};
use moo_daemon_core::daemon::{DaemonQuoteClient, DaemonService, DaemonWatchlistClient};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn us_aapl() -> Security {
    Security::new(Market::Us, "AAPL")
}

fn e2e_path() -> std::path::PathBuf {
    let p = std::env::temp_dir().join("moo-ipc-capability-e2e.json");
    let _ = std::fs::remove_file(&p);
    p
}

/// Minimal fake quote client: never touches the OpenD transport in these
/// tests, which only exercise the daemon session/event-forwarder path.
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
        panic!("not used in capability negotiation tests")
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
                    Output = Result<
                        moo::opend::request_history_kline::GetHistoryKlineResult,
                        MooError,
                    >,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(async move {
            Ok(moo::opend::request_history_kline::GetHistoryKlineResult {
                security,
                period,
                candles: Vec::new(),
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

/// Send a request frame and await the response frame.
async fn e2e_req(
    writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
    reader: &mut tokio::io::ReadHalf<tokio::io::DuplexStream>,
    request: IpcRequest,
) -> IpcMessage {
    let codec = JsonIpcCodec;
    let bytes = codec.encode(&IpcMessage::Request(request)).unwrap();
    write_message(writer, &codec, &bytes).await;
    read_message(reader, &codec, 2000).await.unwrap()
}

async fn write_message(
    writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
    _codec: &JsonIpcCodec,
    bytes: &[u8],
) {
    let len = u32::try_from(bytes.len()).expect("frame length");
    writer.write_all(&len.to_be_bytes()).await.unwrap();
    writer.write_all(bytes).await.unwrap();
    writer.flush().await.unwrap();
}

async fn read_message(
    reader: &mut tokio::io::ReadHalf<tokio::io::DuplexStream>,
    codec: &JsonIpcCodec,
    timeout_ms: u64,
) -> Result<IpcMessage, ()> {
    let mut lb = [0u8; 4];
    match tokio::time::timeout(
        Duration::from_millis(timeout_ms),
        reader.read_exact(&mut lb),
    )
    .await
    {
        Ok(_) => {}
        Err(_) => return Err(()),
    }
    let l = u32::from_be_bytes(lb) as usize;
    let mut b = vec![0u8; l];
    reader.read_exact(&mut b).await.unwrap();
    codec.decode(&b).map_err(|_| ())
}

fn timeline_key(symbol: Security) -> TimelineDatasetKey {
    TimelineDatasetKey {
        symbol,
        requested_trading_date: "2026-07-28".to_string(),
        interval: TimelineInterval::OneMinute,
        session_scope: TimelineSessionScope::Regular,
    }
}

fn legacy_snapshot(symbol: Security) -> TimelineSnapshot {
    TimelineSnapshot {
        symbol,
        canonical: None,
        session: None,
        points: Vec::new(),
        completed_bars: Vec::new(),
        status: TimelineStatus::Ready,
        generation: 1,
        revision: 1,
        completed_revision: 1,
        live_revision: 0,
        forming_bar: None,
        requested_trading_date: None,
        source: None,
        acquisition_state: None,
    }
}

fn bykey_snapshot(symbol: Security) -> TimelineKeySnapshot {
    TimelineKeySnapshot {
        key: timeline_key(symbol.clone()),
        snapshot: legacy_snapshot(symbol),
    }
}

fn legacy_status(symbol: Security) -> TimelineStatusUpdate {
    TimelineStatusUpdate {
        symbol,
        status: TimelineStatus::Ready,
        generation: 1,
        revision: None,
    }
}

fn bykey_status(symbol: Security) -> TimelineKeyStatusUpdate {
    TimelineKeyStatusUpdate {
        key: timeline_key(symbol),
        status: TimelineStatus::Ready,
        generation: 1,
        revision: None,
    }
}

fn legacy_reset(symbol: Security) -> TimelineResetRequired {
    TimelineResetRequired {
        symbol,
        generation: 1,
        revision: None,
    }
}

fn legacy_timeline_events(symbol: Security) -> Vec<moo::IpcEvent> {
    vec![
        moo::IpcEvent::TimelineSnapshotUpdated(legacy_snapshot(symbol.clone())),
        moo::IpcEvent::TimelineReplacement(legacy_snapshot(symbol.clone())),
        moo::IpcEvent::TimelineStatus(legacy_status(symbol.clone())),
        moo::IpcEvent::TimelineResetRequired(legacy_reset(symbol)),
    ]
}

fn bykey_timeline_events(symbol: Security) -> Vec<moo::IpcEvent> {
    vec![
        moo::IpcEvent::TimelineSnapshotUpdatedByKey(bykey_snapshot(symbol.clone())),
        moo::IpcEvent::TimelineReplacementByKey(bykey_snapshot(symbol.clone())),
        moo::IpcEvent::TimelineStatusByKey(bykey_status(symbol.clone())),
        moo::IpcEvent::TimelineResetRequiredByKey(moo::TimelineKeyResetRequired {
            key: timeline_key(symbol),
            generation: 1,
            revision: None,
        }),
    ]
}

#[tokio::test]
async fn legacy_subscribe_receives_legacy_and_bykey_events() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = Arc::new(DaemonService::with_quote_client(
        fake,
        e2e_path(),
        Duration::from_secs(60),
    ));
    let svc2 = Arc::clone(&service);
    let (client, server) = tokio::io::duplex(16384);
    let _session = tokio::spawn(async move {
        let _ = moo_daemon_core::ipc::serve_connection(svc2, server).await;
    });
    let (mut reader, mut writer) = tokio::io::split(client);

    let resp = e2e_req(
        &mut writer,
        &mut reader,
        IpcRequest::SubscribeEvents {
            request_id: Some(1),
        },
    )
    .await;
    assert_eq!(
        resp,
        IpcMessage::Response(IpcResponse::EventsSubscribed {
            request_id: Some(1)
        })
    );

    let aapl = us_aapl();
    for event in legacy_timeline_events(aapl.clone())
        .into_iter()
        .chain(bykey_timeline_events(aapl.clone()))
    {
        service.broadcast_event(event).await;
    }

    // Legacy client must receive all 8 events (4 legacy + 4 bykey).
    let mut received = 0;
    while received < 8 {
        match read_message(&mut reader, &JsonIpcCodec, 2000).await {
            Ok(IpcMessage::Event(_)) => received += 1,
            Ok(_) => panic!("unexpected non-event message"),
            Err(_) => panic!("timed out after {received} events"),
        }
    }
    // No extra events should be queued.
    assert!(read_message(&mut reader, &JsonIpcCodec, 50).await.is_err());

    drop(writer);
}

#[tokio::test]
async fn bykey_capable_client_receives_only_keyed_timeline_events() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = Arc::new(DaemonService::with_quote_client(
        fake,
        e2e_path(),
        Duration::from_secs(60),
    ));
    let svc2 = Arc::clone(&service);
    let (client, server) = tokio::io::duplex(16384);
    let _session = tokio::spawn(async move {
        let _ = moo_daemon_core::ipc::serve_connection(svc2, server).await;
    });
    let (mut reader, mut writer) = tokio::io::split(client);

    let resp = e2e_req(
        &mut writer,
        &mut reader,
        IpcRequest::SubscribeEventsWithCapabilities {
            request_id: Some(7),
            event_capabilities: vec![IpcEventCapability::TimelineByKey],
        },
    )
    .await;
    assert_eq!(
        resp,
        IpcMessage::Response(IpcResponse::EventsSubscribedWithCapabilities {
            request_id: Some(7),
            accepted_capabilities: vec![IpcEventCapability::TimelineByKey],
        })
    );

    let aapl = us_aapl();
    for event in legacy_timeline_events(aapl.clone())
        .into_iter()
        .chain(bykey_timeline_events(aapl.clone()))
    {
        service.broadcast_event(event).await;
    }

    // ByKey client must receive exactly the 4 keyed events; the 4 legacy
    // timeline events must be suppressed at the session forwarder.
    let mut received = 0;
    while received < 4 {
        match read_message(&mut reader, &JsonIpcCodec, 2000).await {
            Ok(IpcMessage::Event(moo::IpcEvent::TimelineSnapshotUpdatedByKey(_)))
            | Ok(IpcMessage::Event(moo::IpcEvent::TimelineReplacementByKey(_)))
            | Ok(IpcMessage::Event(moo::IpcEvent::TimelineStatusByKey(_)))
            | Ok(IpcMessage::Event(moo::IpcEvent::TimelineResetRequiredByKey(_))) => {
                received += 1;
            }
            Ok(IpcMessage::Event(other)) => {
                panic!("ByKey client received legacy timeline event: {other:?}")
            }
            Ok(_) => panic!("unexpected non-event message"),
            Err(_) => panic!("timed out after {received} events"),
        }
    }
    // No extra events (no legacy events leaked through).
    assert!(read_message(&mut reader, &JsonIpcCodec, 50).await.is_err());

    drop(writer);
}

#[tokio::test]
async fn capability_client_still_receives_nontimeline_events() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = Arc::new(DaemonService::with_quote_client(
        fake,
        e2e_path(),
        Duration::from_secs(60),
    ));
    let svc2 = Arc::clone(&service);
    let (client, server) = tokio::io::duplex(16384);
    let _session = tokio::spawn(async move {
        let _ = moo_daemon_core::ipc::serve_connection(svc2, server).await;
    });
    let (mut reader, mut writer) = tokio::io::split(client);

    let resp = e2e_req(
        &mut writer,
        &mut reader,
        IpcRequest::SubscribeEventsWithCapabilities {
            request_id: Some(2),
            event_capabilities: vec![IpcEventCapability::TimelineByKey],
        },
    )
    .await;
    assert!(matches!(
        resp,
        IpcMessage::Response(IpcResponse::EventsSubscribedWithCapabilities { .. })
    ));

    service
        .broadcast_event(moo::IpcEvent::Heartbeat { unix_ms: 42 })
        .await;
    match read_message(&mut reader, &JsonIpcCodec, 2000).await {
        Ok(IpcMessage::Event(moo::IpcEvent::Heartbeat { unix_ms: 42 })) => {}
        other => panic!("expected heartbeat, got {other:?}"),
    }

    drop(writer);
}
