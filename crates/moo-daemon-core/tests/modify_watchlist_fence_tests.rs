//! Mutation-fence correctness regression tests (Phase 471 §4.1).
//!
//! Verifies the legacy `IpcRequest::ModifyWatchlist` handler now derives the
//! returned `WatchlistMutationFence` from authoritative daemon state instead
//! of the previous hard-coded `daemon_epoch: 1` /
//! `confirmed_membership_generation: 1` / `base_membership_generation: 0` /
//! `base_connection_generation: 0` values.
//!
//! Coverage:
//!   1. legacy fence matches the daemon's current publication epoch, the
//!      current membership version (as both base and confirmed because the
//!      legacy path does not commit), and the current connection generation;
//!   2. legacy fence preserves `mutation_id` from the request id (defaulting
//!      to 0 when absent);
//!   3. the configured `ModifyConfiguredWatchlist` path still validates the
//!      request's `base_membership_generation` against the current
//!      publication version and rejects stale bases;
//!   4. after a successful configured mutation, the publication version
//!      advances and the next mutation must carry the new base;
//!   5. both paths share the same daemon_epoch and connection_generation
//!      sources (no hidden divergence).

use std::{future::Future, pin::Pin, sync::Arc, time::Duration};

use moo::{
    ipc::{IpcCodec, JsonIpcCodec},
    BasicQuoteStream, GetBasicQuoteResult, GetCandlesResult, GetOrderBookResult, GetTickerResult,
    GetTimelineResult, IpcMessage, IpcRequest, IpcResponse, KlinePeriod, Market, MooError,
    OpenDConnectionState, OpenDConnectionStatus, Security, SubType, WatchlistGroup,
    WatchlistGroupName, WatchlistGroupType, WatchlistGroupTypeFilter, WatchlistItem,
    WatchlistModifyOp, WatchlistModifyOperation, WatchlistSecurityType,
};
use moo_daemon_core::daemon::{DaemonQuoteClient, DaemonService, DaemonWatchlistClient};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn us_aapl() -> Security {
    Security::new(Market::Us, "AAPL")
}

fn us_nvda() -> Security {
    Security::new(Market::Us, "NVDA")
}

fn e2e_path(suffix: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    // Use a per-test subdirectory so the static-metadata cache file (which is
    // `parent(persistence_path) / "static-metadata.json"`) does not collide
    // between tests.
    let dir = std::env::temp_dir().join(format!(
        "moo-modify-watchlist-fence-e2e-{suffix}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir.join("subscriptions.json")
}

#[derive(Default)]
struct FakeQuoteClient {
    modify_calls: tokio::sync::Mutex<Vec<(String, WatchlistModifyOp, Vec<Security>)>>,
    member_calls: tokio::sync::Mutex<Vec<String>>,
    connection_generation: tokio::sync::Mutex<u64>,
    /// Pre-populated groups; tests set this via [`FakeQuoteClient::set_watchlist`].
    watchlist_groups: tokio::sync::Mutex<Vec<WatchlistGroup>>,
    /// Pre-populated per-group securities.
    watchlist_items: tokio::sync::Mutex<std::collections::HashMap<String, Vec<WatchlistItem>>>,
}

impl FakeQuoteClient {
    async fn modify_call_count(&self) -> usize {
        self.modify_calls.lock().await.len()
    }
    async fn set_connection_generation(&self, gen: u64) {
        *self.connection_generation.lock().await = gen;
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
}

impl DaemonWatchlistClient for FakeQuoteClient {
    fn connection_generation<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Option<u64>> + Send + 'a>> {
        Box::pin(async move { Some(*self.connection_generation.lock().await) })
    }
    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async move { Ok(self.watchlist_groups.lock().await.clone()) })
    }
    fn get_user_security_groups_by_type<'a>(
        &'a self,
        _group_type: WatchlistGroupTypeFilter,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async move { Ok(self.watchlist_groups.lock().await.clone()) })
    }
    fn get_user_securities<'a>(
        &'a self,
        group_name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>> {
        let name = group_name.to_string();
        Box::pin(async move {
            self.member_calls.lock().await.push(name.clone());
            // Track the fake's current members per group so the handler's
            // post-mutation read returns the updated set. The handler calls
            // `get_watchlist_securities_from_opend` after `modify_user_security`
            // to obtain the confirmed order.
            let stored = {
                let mut items = self.watchlist_items.lock().await;
                let entry = items.entry(name.clone()).or_default();
                if entry.is_empty() {
                    entry.push(WatchlistItem {
                        security: us_aapl(),
                        name: None,
                        groups: vec![name.clone()],
                        security_type: WatchlistSecurityType::Equity,
                        is_us_market: true,
                        eligible_for_auto_subscribe: true,
                    });
                }
                entry.clone()
            };
            Ok(stored)
        })
    }
    fn modify_user_security<'a>(
        &'a self,
        group_name: &'a str,
        op: WatchlistModifyOp,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        let name = group_name.to_string();
        Box::pin(async move {
            self.modify_calls
                .lock()
                .await
                .push((name.clone(), op, securities.clone()));
            // Apply the mutation to the fake's stored members so the next
            // `get_user_securities` returns the post-mutation set.
            let mut items = self.watchlist_items.lock().await;
            let entry = items.entry(name).or_default();
            match op {
                WatchlistModifyOp::Add => {
                    for sec in securities {
                        if !entry.iter().any(|i| i.security == sec) {
                            entry.push(WatchlistItem {
                                security: sec,
                                name: None,
                                groups: Vec::new(),
                                security_type: WatchlistSecurityType::Equity,
                                is_us_market: true,
                                eligible_for_auto_subscribe: true,
                            });
                        }
                    }
                }
                WatchlistModifyOp::Remove => {
                    entry.retain(|i| !securities.contains(&i.security));
                }
                WatchlistModifyOp::MoveOut => {
                    // MoveOut is a remove-from-group semantic; treat as remove.
                    entry.retain(|i| !securities.contains(&i.security));
                }
            }
            Ok(())
        })
    }
}

impl DaemonQuoteClient for FakeQuoteClient {
    fn subscribe_push_stream(&self) -> BasicQuoteStream {
        panic!("not used in modify-watchlist-fence tests")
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
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<moo::MarketState>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(securities
                .into_iter()
                .map(|security| moo::MarketState {
                    security,
                    state: moo::MarketStateKind::Unknown(0),
                    source: moo::MarketStateSource::OpenD,
                    raw_state: None,
                })
                .collect())
        })
    }
    fn get_rise_fall_distribution<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<moo::MarketBreadthSnapshot, MooError>> + Send + 'a>>
    {
        Box::pin(async {
            Ok(moo::MarketBreadthSnapshot {
                market: moo::Market::Us,
                plate: None,
                ranges: Vec::new(),
                total_count: 0,
                received_at: std::time::SystemTime::now(),
            })
        })
    }
}

async fn write_message(writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>, bytes: &[u8]) {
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
    if tokio::time::timeout(
        Duration::from_millis(timeout_ms),
        reader.read_exact(&mut lb),
    )
    .await
    .is_err()
    {
        return Err(());
    }
    let l = u32::from_be_bytes(lb) as usize;
    let mut b = vec![0u8; l];
    reader.read_exact(&mut b).await.unwrap();
    codec.decode(&b).map_err(|_| ())
}

async fn e2e_req(
    writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
    reader: &mut tokio::io::ReadHalf<tokio::io::DuplexStream>,
    request: IpcRequest,
) -> IpcMessage {
    let codec = JsonIpcCodec;
    let bytes = codec.encode(&IpcMessage::Request(request)).unwrap();
    write_message(writer, &bytes).await;
    read_message(reader, &codec, 2000).await.unwrap()
}

async fn spawn_session(
    service: Arc<DaemonService>,
) -> (
    tokio::io::ReadHalf<tokio::io::DuplexStream>,
    tokio::io::WriteHalf<tokio::io::DuplexStream>,
) {
    let (client, server) = tokio::io::duplex(16384);
    tokio::spawn(async move {
        let _ = moo_daemon_core::ipc::serve_connection(service, server).await;
    });
    let (reader, writer) = tokio::io::split(client);
    (reader, writer)
}

async fn build_service(
    fake: Arc<FakeQuoteClient>,
    group_name: &str,
    seed: Vec<Security>,
    path_suffix: &str,
    connection_generation: u64,
) -> Arc<DaemonService> {
    // Pre-populate the fake with the test group so the cold bootstrap finds
    // it in the static-metadata repository.
    let group = WatchlistGroup {
        name: group_name.to_string(),
        group_type: WatchlistGroupType::Custom,
        raw_name_hex: None,
    };
    let item = WatchlistItem {
        security: us_aapl(),
        name: None,
        groups: vec![group_name.to_string()],
        security_type: WatchlistSecurityType::Equity,
        is_us_market: true,
        eligible_for_auto_subscribe: true,
    };
    fake.set_watchlist(vec![group], vec![(group_name, vec![item])])
        .await;
    let service = Arc::new(DaemonService::with_quote_client(
        fake,
        e2e_path(path_suffix),
        Duration::from_secs(60),
    ));
    // Install a known OpenD connection generation so `opend_connection_generation`
    // returns a deterministic non-zero value for fence assertions.
    service
        .set_opend_status(OpenDConnectionStatus {
            state: OpenDConnectionState::Disconnected,
            generation: connection_generation,
        })
        .await;
    // Warm the static-metadata repository via a known read path. This drives
    // the cold bootstrap exactly once so subsequent `static_metadata_snapshot`
    // calls hit the in-memory cache.
    let name = WatchlistGroupName::new(group_name).expect("group name");
    let _ = service
        .get_configured_custom_group_symbols(group_name)
        .await
        .expect("warm static metadata");
    // Seed the in-memory publication by performing a configured commit so the
    // publication has a non-zero epoch/version. The commit also stamps the
    // current connection generation.
    let _ = service
        .commit_configured_watchlist_membership(
            0,
            name,
            seed,
            connection_generation,
            moo_domain::WatchlistPublicationSource::Add,
        )
        .await
        .expect("seed commit");
    service
}

#[tokio::test]
async fn legacy_modify_watchlist_fence_derives_from_publication() {
    let fake = Arc::new(FakeQuoteClient::default());
    fake.set_connection_generation(7).await;
    let service = build_service(
        fake.clone(),
        "LegacyFenceGroup",
        vec![us_aapl()],
        "legacy",
        7,
    )
    .await;

    let publication_before = service.watchlist_membership_publication().await;
    assert_ne!(
        publication_before.daemon_epoch, 0,
        "daemon epoch must be set by the seed commit"
    );

    let (mut reader, mut writer) = spawn_session(service.clone()).await;
    let resp = e2e_req(
        &mut writer,
        &mut reader,
        IpcRequest::ModifyWatchlist {
            request_id: Some(42),
            group_name: WatchlistGroupName::new("LegacyFenceGroup").unwrap(),
            operation: WatchlistModifyOperation::Add,
            symbols: vec![us_aapl()],
        },
    )
    .await;

    let IpcMessage::Response(IpcResponse::WatchlistModified { fence, .. }) = resp else {
        panic!("expected WatchlistModified response, got {resp:?}");
    };

    // (1) epoch / generation identity must be authoritative daemon state.
    assert_eq!(fence.daemon_epoch, publication_before.daemon_epoch);
    assert_eq!(fence.base_membership_generation, publication_before.version);
    assert_eq!(
        fence.confirmed_membership_generation, publication_before.version,
        "legacy path does not commit; base and confirmed must match"
    );

    // (2) mutation identity must come from the request id.
    assert_eq!(fence.mutation_id, 42);

    // (3) connection generation must be the current daemon value.
    assert_eq!(fence.confirmed_connection_generation, 7);
    assert_eq!(fence.base_connection_generation, 7);

    // (4) the OpenD write was issued exactly once.
    assert_eq!(fake.modify_call_count().await, 1);

    drop(writer);
}

#[tokio::test]
async fn legacy_modify_watchlist_fence_default_mutation_id_when_request_id_absent() {
    let fake = Arc::new(FakeQuoteClient::default());
    fake.set_connection_generation(2).await;
    let service = build_service(fake.clone(), "NoRequestIdGroup", Vec::new(), "no-rid", 2).await;

    let (mut reader, mut writer) = spawn_session(service.clone()).await;
    let resp = e2e_req(
        &mut writer,
        &mut reader,
        IpcRequest::ModifyWatchlist {
            request_id: None,
            group_name: WatchlistGroupName::new("NoRequestIdGroup").unwrap(),
            operation: WatchlistModifyOperation::Add,
            symbols: vec![us_aapl()],
        },
    )
    .await;
    let IpcMessage::Response(IpcResponse::WatchlistModified { fence, .. }) = resp else {
        panic!("expected WatchlistModified, got {resp:?}");
    };
    assert_eq!(
        fence.mutation_id, 0,
        "missing request id must default mutation_id to 0, not a random value"
    );
    drop(writer);
}

#[tokio::test]
async fn configured_modify_watchlist_rejects_stale_membership_base() {
    let fake = Arc::new(FakeQuoteClient::default());
    fake.set_connection_generation(3).await;
    let service = build_service(fake.clone(), "StaleFenceGroup", vec![us_aapl()], "stale", 3).await;

    // First mutation: bump the publication by performing a successful
    // configured mutation.
    let (mut reader, mut writer) = spawn_session(service.clone()).await;
    let first = e2e_req(
        &mut writer,
        &mut reader,
        IpcRequest::ModifyConfiguredWatchlist {
            request_id: Some(1),
            mutation_id: 1,
            base_membership_generation: 1,
            base_connection_generation: 1,
            group_name: WatchlistGroupName::new("StaleFenceGroup").unwrap(),
            operation: WatchlistModifyOperation::Add,
            symbols: vec![us_nvda()],
        },
    )
    .await;
    let IpcMessage::Response(IpcResponse::WatchlistModified { fence, .. }) = first else {
        panic!("expected WatchlistModified, got {first:?}");
    };
    let advanced_version = fence.confirmed_membership_generation;
    assert!(
        advanced_version > fence.base_membership_generation,
        "configured mutation must advance the publication version"
    );

    // Second mutation with the OLD base: the configured handler must reject.
    let (mut reader, mut writer) = spawn_session(service.clone()).await;
    let stale = e2e_req(
        &mut writer,
        &mut reader,
        IpcRequest::ModifyConfiguredWatchlist {
            request_id: Some(2),
            mutation_id: 2,
            base_membership_generation: 1, // stale
            base_connection_generation: 3,
            group_name: WatchlistGroupName::new("StaleFenceGroup").unwrap(),
            operation: WatchlistModifyOperation::Add,
            symbols: vec![us_aapl()],
        },
    )
    .await;
    let IpcMessage::Response(IpcResponse::WatchlistError { message, .. }) = stale else {
        panic!("expected WatchlistError for stale base, got {stale:?}");
    };
    assert!(
        message.contains("stale watchlist membership mutation base"),
        "error must name the stale-base cause: {message}"
    );
    drop(writer);
}

#[tokio::test]
async fn legacy_and_configured_paths_share_daemon_epoch_source() {
    let fake = Arc::new(FakeQuoteClient::default());
    fake.set_connection_generation(11).await;
    let service = build_service(
        fake.clone(),
        "SharedEpochGroup",
        vec![us_aapl()],
        "shared",
        11,
    )
    .await;

    let (mut reader, mut writer) = spawn_session(service.clone()).await;

    // Drive a successful configured mutation so the publication advances.
    let configured = e2e_req(
        &mut writer,
        &mut reader,
        IpcRequest::ModifyConfiguredWatchlist {
            request_id: Some(10),
            mutation_id: 10,
            base_membership_generation: 1,
            base_connection_generation: 1,
            group_name: WatchlistGroupName::new("SharedEpochGroup").unwrap(),
            operation: WatchlistModifyOperation::Add,
            symbols: vec![us_aapl()],
        },
    )
    .await;
    let IpcMessage::Response(IpcResponse::WatchlistModified { fence: cf, .. }) = configured else {
        panic!("expected WatchlistModified, got {configured:?}");
    };

    // Follow-up legacy mutation in the same session.
    let legacy = e2e_req(
        &mut writer,
        &mut reader,
        IpcRequest::ModifyWatchlist {
            request_id: Some(11),
            group_name: WatchlistGroupName::new("SharedEpochGroup").unwrap(),
            operation: WatchlistModifyOperation::Add,
            symbols: vec![us_aapl()],
        },
    )
    .await;
    let IpcMessage::Response(IpcResponse::WatchlistModified { fence: lf, .. }) = legacy else {
        panic!("expected WatchlistModified, got {legacy:?}");
    };

    // Both paths must report the same daemon epoch and the same connection
    // generation because they both consult the same daemon-side sources.
    assert_eq!(cf.daemon_epoch, lf.daemon_epoch);
    assert_eq!(
        cf.confirmed_connection_generation,
        lf.confirmed_connection_generation
    );
    // The configured path bumped the publication; the legacy path does not.
    // The legacy `confirmed_membership_generation` therefore lags the
    // configured one but is still authoritative for the legacy semantics.
    assert!(
        lf.confirmed_membership_generation <= cf.confirmed_membership_generation,
        "legacy confirmed must not exceed the post-configured bump"
    );
    drop(writer);
}
