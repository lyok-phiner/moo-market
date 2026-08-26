use super::*;
use crate::daemon::{
    static_metadata::{
        OpenDStaticMetadataRepository, StaticMetadataScope, StaticMetadataSource,
        STATIC_METADATA_SCHEMA_VERSION,
    },
    DaemonQuoteClient, DaemonWatchlistClient,
};
use moo::api::{
    GetWatchlistSecuritiesResult, WatchlistGroup, WatchlistGroupType, WatchlistItem,
    WatchlistModifyOp, WatchlistSecurityType,
};
use moo::{
    BasicQuoteStream, GetBasicQuoteResult, GetCandlesResult, GetMarketSnapshotResult,
    GetOrderBookResult, GetPlateSetResult, GetTickerResult, GetTimelineResult, KlinePeriod, Market,
    MarketBreadthSnapshot, MarketState, PlateSetType, SubType, WatchlistGroupName,
    WatchlistGroupTypeFilter,
};
use std::{
    collections::HashMap,
    future::Future,
    path::Path,
    pin::Pin,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

fn s(code: &str) -> Security {
    Security::new(Market::Us, code)
}

#[test]
fn remote_state_classification_covers_failure_shapes() {
    let o = vec![s("A"), s("B"), s("C")];
    let t = vec![s("B"), s("A"), s("C")];
    assert_eq!(classify(&o, &o, &t), RemoteState::ExactOriginal);
    assert_eq!(classify(&t, &o, &t), RemoteState::ExactTarget);
    assert_eq!(classify(&[], &o, &t), RemoteState::Empty);
    assert_eq!(classify(&o[..2], &o, &t), RemoteState::PartialSubset);
    assert_eq!(
        classify(&[s("A"), s("A")], &o, &t),
        RemoteState::DuplicateOrMalformed
    );
    assert_eq!(
        classify(&[s("A"), s("B"), s("X")], &o, &t),
        RemoteState::UnexpectedMembership
    );
    assert_eq!(
        classify(&[s("C"), s("B"), s("A")], &o, &t),
        RemoteState::UnexpectedOrder
    );
}

fn item(code: &str) -> WatchlistItem {
    WatchlistItem {
        security: s(code),
        name: None,
        groups: vec!["MINE".to_string()],
        security_type: WatchlistSecurityType::Equity,
        is_us_market: true,
        eligible_for_auto_subscribe: true,
    }
}

/// Mock that serves a deterministic MINE custom group with members so the
/// repository can cold-bootstrap a known snapshot, and that tracks READ vs
/// WRITE calls and can fail a WRITE.
struct ReorderMock {
    members: Vec<Security>,
    fail_modify: bool,
    fail_on_call: Option<usize>,
    modify_calls: AtomicUsize,
    read_calls: AtomicUsize,
    write_ops: std::sync::Mutex<Vec<WatchlistModifyOp>>,
}
impl ReorderMock {
    fn abc() -> Self {
        ReorderMock {
            members: vec![s("A"), s("B"), s("C")],
            fail_modify: false,
            fail_on_call: None,
            modify_calls: AtomicUsize::new(0),
            read_calls: AtomicUsize::new(0),
            write_ops: std::sync::Mutex::new(Vec::new()),
        }
    }
}
impl DaemonWatchlistClient for ReorderMock {
    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        self.get_user_security_groups_by_type(WatchlistGroupTypeFilter::Custom)
    }
    fn get_user_security_groups_by_type<'a>(
        &'a self,
        _: WatchlistGroupTypeFilter,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.read_calls.fetch_add(1, Ordering::Relaxed);
            Ok(vec![WatchlistGroup {
                name: "MINE".to_string(),
                group_type: WatchlistGroupType::Custom,
                raw_name_hex: None,
            }])
        })
    }
    fn get_user_securities<'a>(
        &'a self,
        _: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>> {
        let items = self
            .members
            .iter()
            .map(|x| item(&x.code))
            .collect::<Vec<_>>();
        Box::pin(async move {
            self.read_calls.fetch_add(1, Ordering::Relaxed);
            Ok(items)
        })
    }
    fn modify_user_security<'a>(
        &'a self,
        _: &'a str,
        op: WatchlistModifyOp,
        _: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        let call = self.modify_calls.fetch_add(1, Ordering::Relaxed) + 1;
        self.write_ops.lock().unwrap().push(op);
        let fail = self.fail_modify || self.fail_on_call == Some(call);
        Box::pin(async move {
            if fail {
                Err(MooError::Internal("write fail".into()))
            } else {
                Ok(())
            }
        })
    }
}

fn repo(
    mock: &std::sync::Arc<ReorderMock>,
    dir: &Path,
) -> std::sync::Arc<OpenDStaticMetadataRepository> {
    std::sync::Arc::new(OpenDStaticMetadataRepository::new(
        mock.clone(),
        dir.join("x"),
        StaticMetadataScope::default_profile(),
    ))
}

// O1 — Repository-only preflight (pure, no I/O).
#[test]
fn o1_preflight_from_snapshot_no_read() {
    let snap = snapshot_mine();
    let plan = prepare_reorder(&snap, "MINE", &s("B"), WatchlistMoveDirection::Up).unwrap();
    assert_eq!(plan.original, vec![s("A"), s("B"), s("C")]);
    assert_eq!(plan.old_index, 1);
    assert_eq!(plan.new_index, 0);
    assert_eq!(plan.target.unwrap(), vec![s("B"), s("A"), s("C")]);
}

// O2 — Invalid reorder (unknown group / missing member) is local, no WRITE.
#[test]
fn o2_invalid_reorder_errors_no_write() {
    let snap = snapshot_mine();
    assert!(prepare_reorder(&snap, "NO_SUCH", &s("A"), WatchlistMoveDirection::Up).is_err());
    assert!(prepare_reorder(&snap, "MINE", &s("Z"), WatchlistMoveDirection::Up).is_err());
}

// O3 — Successful reorder WRITE commits and reconciles the repository, with
// zero additional static READ after the single cold bootstrap.
#[tokio::test]
async fn o3_success_write_no_post_read() {
    let mock = std::sync::Arc::new(ReorderMock::abc());
    let dir = tempfile::tempdir().unwrap();
    let r = repo(&mock, dir.path());
    let base = r.get_snapshot().await.unwrap();
    let reads_after_bootstrap = mock.read_calls.load(Ordering::Relaxed);

    let plan = prepare_reorder(&base, "MINE", &s("B"), WatchlistMoveDirection::Up).unwrap();
    let target = plan.target.clone().unwrap();
    let (confirmed, writes) = execute_reorder_writes(
        &r,
        &base,
        mock.as_ref(),
        "MINE",
        &plan.original,
        &target,
        None,
    )
    .await
    .unwrap();
    assert_eq!(confirmed, vec![s("B"), s("A"), s("C")]);
    assert_eq!(writes, 2);
    assert_eq!(mock.modify_calls.load(Ordering::Relaxed), 2);
    // No additional static READ after the bootstrap.
    assert_eq!(
        mock.read_calls.load(Ordering::Relaxed),
        reads_after_bootstrap
    );
    // Repository reconciled to the target order, revision +1.
    let after = r.get_snapshot().await.unwrap();
    let order: Vec<Security> = after
        .members_by_group
        .get("MINE")
        .unwrap()
        .securities
        .iter()
        .map(|i| i.security.clone())
        .collect();
    assert_eq!(order, vec![s("B"), s("A"), s("C")]);
}

// GOV-057 — MoveOut succeeds, Add fails: remote state is uncertain and
// local metadata must not fabricate the target order.
#[tokio::test]
async fn gov057_move_out_success_add_failure_marks_stale_without_local_commit() {
    let mock = std::sync::Arc::new(ReorderMock {
        fail_on_call: Some(2),
        ..ReorderMock::abc()
    });
    let dir = tempfile::tempdir().unwrap();
    let r = repo(&mock, dir.path());
    let base = r.get_snapshot().await.unwrap();
    let plan = prepare_reorder(&base, "MINE", &s("B"), WatchlistMoveDirection::Up).unwrap();
    let result = execute_reorder_writes(
        &r,
        &base,
        mock.as_ref(),
        "MINE",
        &plan.original,
        plan.target.as_ref().unwrap(),
        None,
    )
    .await;
    assert!(result.is_err());
    assert_eq!(mock.modify_calls.load(Ordering::Relaxed), 2);
    assert_eq!(base.revision, r.get_snapshot().await.unwrap().revision);
    assert!(r.is_stale().await);
    assert_eq!(
        *mock.write_ops.lock().unwrap(),
        vec![WatchlistModifyOp::MoveOut, WatchlistModifyOp::Add]
    );
}

// O4 — Mutation WRITE failure (first WRITE fails) propagates; no post-write READ;
// repository unchanged.
#[tokio::test]
async fn o4_write_failure_errors_no_post_read() {
    let mock = std::sync::Arc::new(ReorderMock {
        fail_modify: true,
        ..ReorderMock::abc()
    });
    let dir = tempfile::tempdir().unwrap();
    let r = repo(&mock, dir.path());
    let base = r.get_snapshot().await.unwrap();
    let reads_after_bootstrap = mock.read_calls.load(Ordering::Relaxed);
    let rev_before = base.revision;

    let plan = prepare_reorder(&base, "MINE", &s("B"), WatchlistMoveDirection::Up).unwrap();
    let target = plan.target.clone().unwrap();
    let res = execute_reorder_writes(
        &r,
        &base,
        mock.as_ref(),
        "MINE",
        &plan.original,
        &target,
        None,
    )
    .await;
    assert!(res.is_err());
    assert_eq!(mock.modify_calls.load(Ordering::Relaxed), 1);
    assert_eq!(
        mock.read_calls.load(Ordering::Relaxed),
        reads_after_bootstrap
    );
    let after = r.get_snapshot().await.unwrap();
    assert_eq!(after.revision, rev_before);
    // Order unchanged.
    let order: Vec<Security> = after
        .members_by_group
        .get("MINE")
        .unwrap()
        .securities
        .iter()
        .map(|i| i.security.clone())
        .collect();
    assert_eq!(order, vec![s("A"), s("B"), s("C")]);
}

fn snapshot_mine() -> StaticMetadataSnapshot {
    let mut members_by_group = HashMap::new();
    members_by_group.insert(
        "MINE".to_string(),
        GetWatchlistSecuritiesResult {
            group_name: WatchlistGroupName::new("MINE").unwrap(),
            securities: vec![item("A"), item("B"), item("C")],
        },
    );
    StaticMetadataSnapshot {
        schema_version: STATIC_METADATA_SCHEMA_VERSION,
        scope: StaticMetadataScope::default_profile(),
        revision: 1,
        created_at: "0".to_string(),
        refreshed_at: "0".to_string(),
        source: StaticMetadataSource::OpenDBootstrap,
        groups: vec![WatchlistGroup {
            name: "MINE".to_string(),
            group_type: WatchlistGroupType::Custom,
            raw_name_hex: None,
        }],
        members_by_group,
    }
}

// GOV-062: exhaustive service-level fixture. Reorder methods are real;
// unrelated quote methods fail loudly so dependency expansion cannot hide.
struct Gov062Client {
    generation: AtomicU64,
    writes: Mutex<Vec<(WatchlistModifyOp, Vec<Security>, u64)>>,
}
impl Gov062Client {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            generation: AtomicU64::new(0),
            writes: Mutex::new(Vec::new()),
        })
    }
}
impl DaemonWatchlistClient for Gov062Client {
    fn connection_generation<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Option<u64>> + Send + 'a>> {
        let g = self.generation.load(Ordering::SeqCst);
        Box::pin(async move { Some(g) })
    }
    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        self.get_user_security_groups_by_type(WatchlistGroupTypeFilter::All)
    }
    fn get_user_security_groups_by_type<'a>(
        &'a self,
        _: WatchlistGroupTypeFilter,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async {
            Ok(vec![WatchlistGroup {
                name: "MINE".into(),
                group_type: WatchlistGroupType::Custom,
                raw_name_hex: None,
            }])
        })
    }
    fn get_user_securities<'a>(
        &'a self,
        _: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(vec![item("A"), item("B"), item("C")]) })
    }
    fn modify_user_security<'a>(
        &'a self,
        _: &'a str,
        op: WatchlistModifyOp,
        items: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        let g = self.generation.load(Ordering::SeqCst);
        self.writes.lock().unwrap().push((op, items, g));
        Box::pin(async { Ok(()) })
    }
}
impl DaemonQuoteClient for Gov062Client {
    fn subscribe_push_stream(&self) -> BasicQuoteStream {
        panic!("unexpected subscribe_push_stream")
    }
    fn subscribe<'a>(
        &'a self,
        _: Vec<Security>,
        _: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async { panic!("unexpected subscribe") })
    }
    fn unsubscribe<'a>(
        &'a self,
        _: Vec<Security>,
        _: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async { panic!("unexpected unsubscribe") })
    }
    fn get_basic_quote<'a>(
        &'a self,
        _: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetBasicQuoteResult>, MooError>> + Send + 'a>> {
        Box::pin(async { panic!("unexpected get_basic_quote") })
    }
    fn get_market_snapshot<'a>(
        &'a self,
        _: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetMarketSnapshotResult>, MooError>> + Send + 'a>>
    {
        Box::pin(async { panic!("unexpected get_market_snapshot") })
    }
    fn get_order_book<'a>(
        &'a self,
        _: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetOrderBookResult>, MooError>> + Send + 'a>> {
        Box::pin(async { panic!("unexpected get_order_book") })
    }
    fn get_ticker<'a>(
        &'a self,
        _: Security,
        _: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetTickerResult, MooError>> + Send + 'a>> {
        Box::pin(async { panic!("unexpected get_ticker") })
    }
    fn get_candles<'a>(
        &'a self,
        _: Security,
        _: KlinePeriod,
        _: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetCandlesResult, MooError>> + Send + 'a>> {
        Box::pin(async { panic!("unexpected get_candles") })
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
        Box::pin(async { panic!("unexpected request_history_kline") })
    }
    fn get_market_state<'a>(
        &'a self,
        _: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<MarketState>, MooError>> + Send + 'a>> {
        Box::pin(async { panic!("unexpected get_market_state") })
    }
    fn get_rise_fall_distribution<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<MarketBreadthSnapshot, MooError>> + Send + 'a>> {
        Box::pin(async { panic!("unexpected get_rise_fall_distribution") })
    }
    fn get_timeline<'a>(
        &'a self,
        _: Security,
    ) -> Pin<Box<dyn Future<Output = Result<GetTimelineResult, MooError>> + Send + 'a>> {
        Box::pin(async { panic!("unexpected get_timeline") })
    }
    fn get_subscription_status<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<moo::opend::SubscriptionStatus, MooError>> + Send + 'a>>
    {
        Box::pin(async { panic!("unexpected get_subscription_status") })
    }
    fn get_plate_security<'a>(
        &'a self,
        _: Security,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Security>, MooError>> + Send + 'a>> {
        Box::pin(async { panic!("unexpected get_plate_security") })
    }
    fn get_plate_set<'a>(
        &'a self,
        _: Market,
        _: PlateSetType,
    ) -> Pin<Box<dyn Future<Output = Result<GetPlateSetResult, MooError>> + Send + 'a>> {
        Box::pin(async { panic!("unexpected get_plate_set") })
    }
    fn request_history_kline_all_pages<'a>(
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
        Box::pin(async { panic!("unexpected request_history_kline_all_pages") })
    }
}

struct Gov068WriteGate {
    entered_tx: tokio::sync::oneshot::Sender<()>,
    release_rx: tokio::sync::oneshot::Receiver<()>,
}

struct Gov063ETraceClient {
    inner: Arc<Gov062Client>,
    events: Arc<Mutex<Vec<String>>>,
    before_moveout_gate: Mutex<Option<Gov068WriteGate>>,
    between_writes_gate: Mutex<Option<Gov068WriteGate>>,
}
impl Gov063ETraceClient {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Gov062Client::new(),
            events: Arc::new(Mutex::new(Vec::new())),
            before_moveout_gate: Mutex::new(None),
            between_writes_gate: Mutex::new(None),
        })
    }

    fn set_generation(&self, generation: u64) {
        self.inner.generation.store(generation, Ordering::SeqCst);
    }

    fn writes(&self) -> Vec<(WatchlistModifyOp, Vec<Security>, u64)> {
        self.inner.writes.lock().unwrap().clone()
    }

    fn install_before_moveout_gate(
        &self,
        entered_tx: tokio::sync::oneshot::Sender<()>,
        release_rx: tokio::sync::oneshot::Receiver<()>,
    ) {
        *self.before_moveout_gate.lock().unwrap() = Some(Gov068WriteGate {
            entered_tx,
            release_rx,
        });
    }

    fn install_between_writes_gate(
        &self,
        entered_tx: tokio::sync::oneshot::Sender<()>,
        release_rx: tokio::sync::oneshot::Receiver<()>,
    ) {
        *self.between_writes_gate.lock().unwrap() = Some(Gov068WriteGate {
            entered_tx,
            release_rx,
        });
    }
}
impl Gov063ETraceClient {
    fn push(&self, event: &str) {
        self.events.lock().unwrap().push(event.into());
    }
}
impl DaemonWatchlistClient for Gov063ETraceClient {
    fn connection_generation<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Option<u64>> + Send + 'a>> {
        self.push("Generation");
        self.inner.connection_generation()
    }
    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        self.push("Groups");
        self.inner.get_user_security_groups()
    }
    fn get_user_security_groups_by_type<'a>(
        &'a self,
        f: WatchlistGroupTypeFilter,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        self.push("GroupsByType");
        self.inner.get_user_security_groups_by_type(f)
    }
    fn get_user_securities<'a>(
        &'a self,
        n: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>> {
        self.push("Members");
        self.inner.get_user_securities(n)
    }
    fn modify_user_security<'a>(
        &'a self,
        n: &'a str,
        op: WatchlistModifyOp,
        v: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        let is_move = matches!(op, WatchlistModifyOp::MoveOut);
        let gate = if is_move {
            self.before_moveout_gate.lock().unwrap().take()
        } else {
            self.between_writes_gate.lock().unwrap().take()
        };
        let inner = self.inner.clone();
        let events = self.events.clone();
        Box::pin(async move {
            if let Some(gate) = gate {
                let _ = gate.entered_tx.send(());
                gate.release_rx.await.expect("write gate release");
            }
            events.lock().unwrap().push(if is_move {
                "MoveOutArrived".into()
            } else {
                "AddArrived".into()
            });
            let result = inner.modify_user_security(n, op, v).await;
            events.lock().unwrap().push(if is_move {
                "MoveOutReturned".into()
            } else {
                "AddReturned".into()
            });
            result
        })
    }
}
impl DaemonQuoteClient for Gov063ETraceClient {
    fn subscribe_push_stream(&self) -> BasicQuoteStream {
        panic!("unexpected subscribe_push_stream")
    }
    fn subscribe<'a>(
        &'a self,
        v: Vec<Security>,
        t: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        self.inner.subscribe(v, t)
    }
    fn unsubscribe<'a>(
        &'a self,
        v: Vec<Security>,
        t: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        self.inner.unsubscribe(v, t)
    }
    fn get_basic_quote<'a>(
        &'a self,
        v: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetBasicQuoteResult>, MooError>> + Send + 'a>> {
        self.inner.get_basic_quote(v)
    }
    fn get_market_snapshot<'a>(
        &'a self,
        v: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetMarketSnapshotResult>, MooError>> + Send + 'a>>
    {
        self.inner.get_market_snapshot(v)
    }
    fn get_order_book<'a>(
        &'a self,
        v: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetOrderBookResult>, MooError>> + Send + 'a>> {
        self.inner.get_order_book(v)
    }
    fn get_ticker<'a>(
        &'a self,
        s: Security,
        l: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetTickerResult, MooError>> + Send + 'a>> {
        self.inner.get_ticker(s, l)
    }
    fn get_candles<'a>(
        &'a self,
        s: Security,
        p: KlinePeriod,
        l: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetCandlesResult, MooError>> + Send + 'a>> {
        self.inner.get_candles(s, p, l)
    }
    fn request_history_kline<'a>(
        &'a self,
        s: Security,
        p: KlinePeriod,
        b: &'a str,
        e: &'a str,
        m: i32,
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
        self.inner.request_history_kline(s, p, b, e, m)
    }
    fn get_market_state<'a>(
        &'a self,
        v: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<MarketState>, MooError>> + Send + 'a>> {
        self.inner.get_market_state(v)
    }
    fn get_rise_fall_distribution<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<MarketBreadthSnapshot, MooError>> + Send + 'a>> {
        self.inner.get_rise_fall_distribution()
    }
    fn get_timeline<'a>(
        &'a self,
        s: Security,
    ) -> Pin<Box<dyn Future<Output = Result<GetTimelineResult, MooError>> + Send + 'a>> {
        self.inner.get_timeline(s)
    }
}

#[tokio::test]
async fn gov065_happy_path_proves_instance_owned_reconcile_barrier() {
    let client = Gov063ETraceClient::new();
    let dir = tempfile::tempdir().unwrap();
    let service = Arc::new(crate::daemon::DaemonService::with_quote_client(
        client.clone(),
        dir.path().join("service.json"),
        Duration::from_secs(60),
    ));
    service.static_metadata_snapshot().await.unwrap();
    let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    let barrier_id = 65u64;
    service.install_reconcile_barrier(super::ReorderReconcileTestBarrier {
        barrier_id,
        entered_tx,
        release_rx,
    });
    let (done_tx, mut done_rx) = tokio::sync::oneshot::channel();
    client.events.lock().unwrap().push("ReorderStarted".into());
    let reorder_service = Arc::clone(&service);
    let reorder = tokio::spawn(async move {
        let result = reorder_service
            .reorder_configured_custom_group("MINE", s("B"), moo::WatchlistMoveDirection::Up)
            .await;
        let _ = done_tx.send(result.is_ok());
        result
    });
    let evidence = entered_rx.await.expect("reconcile barrier entered");
    assert_eq!(evidence.barrier_id, barrier_id);
    let events = client.events.lock().unwrap().clone();
    let move_returned = events.iter().position(|e| e == "MoveOutReturned").unwrap();
    let add_returned = events.iter().position(|e| e == "AddReturned").unwrap();
    assert!(move_returned < add_returned);
    assert!(
        done_rx.try_recv().is_err(),
        "reorder must remain incomplete while held"
    );
    release_tx.send(()).unwrap();
    let result = reorder.await.unwrap();
    assert!(result.is_ok());
}

#[tokio::test]
async fn gov068_generation_change_before_moveout_characterization() {
    let client = Gov063ETraceClient::new();
    let dir = tempfile::tempdir().unwrap();
    let service = Arc::new(crate::daemon::DaemonService::with_quote_client(
        client.clone(),
        dir.path().join("service.json"),
        Duration::from_secs(60),
    ));
    let publication_before = service.watchlist_membership_publication().await;
    let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    client.install_before_moveout_gate(entered_tx, release_rx);
    let reorder_service = Arc::clone(&service);
    let reorder = tokio::spawn(async move {
        reorder_service
            .reorder_configured_custom_group("MINE", s("B"), moo::WatchlistMoveDirection::Up)
            .await
    });
    entered_rx.await.unwrap();
    client.set_generation(1);
    release_tx.send(()).unwrap();
    let result = reorder.await.unwrap();
    assert!(result.is_ok());
    let writes = client.writes();
    assert_eq!(writes.len(), 2);
    assert_eq!(writes[0].0, WatchlistModifyOp::MoveOut);
    assert_eq!(writes[1].0, WatchlistModifyOp::Add);
    assert_eq!(writes[0].2, 1);
    assert_eq!(writes[1].2, 1);
    assert_eq!(
        service
            .static_metadata_snapshot()
            .await
            .unwrap()
            .members_by_group["MINE"]
            .securities
            .iter()
            .map(|item| item.security.clone())
            .collect::<Vec<_>>(),
        vec![s("B"), s("A"), s("C")]
    );
    assert!(!service.static_metadata.is_stale().await);
    let publication_after = service.watchlist_membership_publication().await;
    assert!(publication_after.version > publication_before.version);
}

#[tokio::test]
async fn gov068_generation_change_between_moveout_and_add_characterization() {
    let client = Gov063ETraceClient::new();
    let dir = tempfile::tempdir().unwrap();
    let service = Arc::new(crate::daemon::DaemonService::with_quote_client(
        client.clone(),
        dir.path().join("service.json"),
        Duration::from_secs(60),
    ));
    let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    client.install_between_writes_gate(entered_tx, release_rx);
    let reorder_service = Arc::clone(&service);
    let reorder = tokio::spawn(async move {
        reorder_service
            .reorder_configured_custom_group("MINE", s("B"), moo::WatchlistMoveDirection::Up)
            .await
    });
    entered_rx.await.unwrap();
    client.set_generation(1);
    release_tx.send(()).unwrap();
    let result = reorder.await.unwrap();
    assert!(result.is_ok());
    assert_eq!(
        result.as_ref().unwrap().confirmed_connection_generation,
        Some(1)
    );
    let writes = client.writes();
    assert_eq!(writes.len(), 2);
    assert_eq!(writes[0].0, WatchlistModifyOp::MoveOut);
    assert_eq!(writes[1].0, WatchlistModifyOp::Add);
    assert_eq!(writes[0].2, 0);
    assert_eq!(writes[1].2, 1);
    assert!(!service.static_metadata.is_stale().await);
}

#[tokio::test]
async fn gov068_generation_change_after_add_before_reconcile_characterization() {
    let client = Gov063ETraceClient::new();
    let dir = tempfile::tempdir().unwrap();
    let service = Arc::new(crate::daemon::DaemonService::with_quote_client(
        client.clone(),
        dir.path().join("service.json"),
        Duration::from_secs(60),
    ));
    let publication_before = service.watchlist_membership_publication().await;
    let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    service.install_reconcile_barrier(super::ReorderReconcileTestBarrier {
        barrier_id: 680,
        entered_tx,
        release_rx,
    });
    let reorder_service = Arc::clone(&service);
    let reorder = tokio::spawn(async move {
        reorder_service
            .reorder_configured_custom_group("MINE", s("B"), moo::WatchlistMoveDirection::Up)
            .await
    });
    let evidence = entered_rx.await.unwrap();
    assert_eq!(evidence.barrier_id, 680);
    client.set_generation(1);
    release_tx.send(()).unwrap();
    let result = reorder.await.unwrap();
    assert!(result.is_ok());
    assert_eq!(
        result.as_ref().unwrap().confirmed_connection_generation,
        Some(1)
    );
    let writes = client.writes();
    assert_eq!(writes.len(), 2);
    assert_eq!(writes[0].2, 0);
    assert_eq!(writes[1].2, 0);
    assert!(!service.static_metadata.is_stale().await);
    let snapshot = service.static_metadata_snapshot().await.unwrap();
    assert_eq!(
        snapshot.members_by_group["MINE"]
            .securities
            .iter()
            .map(|item| item.security.clone())
            .collect::<Vec<_>>(),
        vec![s("B"), s("A"), s("C")]
    );
    let publication_after = service.watchlist_membership_publication().await;
    assert!(publication_after.version > publication_before.version);
}

#[tokio::test]
async fn gov067_remote_success_local_revision_conflict_marks_stale() {
    let client = Gov063ETraceClient::new();
    let dir = tempfile::tempdir().unwrap();
    let service = Arc::new(crate::daemon::DaemonService::with_quote_client(
        client.clone(),
        dir.path().join("service.json"),
        Duration::from_secs(60),
    ));
    let base = service.static_metadata_snapshot().await.unwrap();
    let base_revision = base.revision;
    let publication_before = service.watchlist_membership_publication().await;
    let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = tokio::sync::oneshot::channel();
    service.install_reconcile_barrier(super::ReorderReconcileTestBarrier {
        barrier_id: 66,
        entered_tx,
        release_rx,
    });
    let reorder_service = Arc::clone(&service);
    let reorder = tokio::spawn(async move {
        reorder_service
            .reorder_configured_custom_group("MINE", s("B"), moo::WatchlistMoveDirection::Up)
            .await
    });
    let evidence = entered_rx.await.expect("barrier entry");
    assert_eq!(evidence.barrier_id, 66);
    let updated = service
        .static_metadata
        .apply_mutation(
            base_revision,
            StaticMetadataMutation::AddMember {
                group_name: "MINE".into(),
                symbols: vec![s("LOCAL")],
            },
        )
        .await
        .unwrap();
    assert_eq!(updated.revision, base_revision + 1);
    assert!(service
        .static_metadata_snapshot()
        .await
        .unwrap()
        .members_by_group["MINE"]
        .securities
        .iter()
        .any(|item| item.security == s("LOCAL")));
    release_tx.send(()).unwrap();
    let result = reorder.await.unwrap();
    assert!(result.is_err(), "conflicted reorder must fail: {result:?}");
    let final_snapshot = service.static_metadata_snapshot().await.unwrap();
    assert_eq!(final_snapshot.revision, updated.revision);
    assert!(final_snapshot.members_by_group["MINE"]
        .securities
        .iter()
        .any(|item| item.security == s("LOCAL")));
    assert!(
        service.static_metadata.is_stale().await,
        "remote success/local conflict must require refresh"
    );
    let publication_after = service.watchlist_membership_publication().await;
    assert_eq!(publication_after.version, publication_before.version);
}

#[tokio::test]
async fn gov062_reorder_fixture_bootstrap_reaches_ready_snapshot() {
    let client = Gov062Client::new();
    let dir = tempfile::tempdir().unwrap();
    let service = crate::daemon::DaemonService::with_quote_client(
        client,
        dir.path().join("service.json"),
        Duration::from_secs(60),
    );
    let snap = service.static_metadata_snapshot().await.unwrap();
    assert_eq!(snap.revision, 1);
    assert_eq!(snap.groups.len(), 1);
    assert_eq!(snap.members_by_group["MINE"].securities.len(), 3);
}

#[tokio::test]
async fn gov062_ready_service_reorder_reaches_both_remote_writes() {
    let client = Gov062Client::new();
    let dir = tempfile::tempdir().unwrap();
    let service = crate::daemon::DaemonService::with_quote_client(
        client.clone(),
        dir.path().join("service.json"),
        Duration::from_secs(60),
    );
    let base = service.static_metadata_snapshot().await.unwrap();
    let result = service
        .reorder_configured_custom_group("MINE", s("B"), moo::WatchlistMoveDirection::Up)
        .await;
    assert!(result.is_ok(), "{result:?}");
    let writes = client.writes.lock().unwrap().clone();
    assert_eq!(writes.len(), 2);
    assert!(matches!(writes[0].0, WatchlistModifyOp::MoveOut));
    assert!(matches!(writes[1].0, WatchlistModifyOp::Add));
    let final_snap = service.static_metadata_snapshot().await.unwrap();
    assert_eq!(final_snap.revision, base.revision + 1);
}

// Phase 471 §4.4: per-group watchlist-reorder serialization.
//
// Verifies the per-group lock map returns the same `Arc<Mutex<()>>` for
// repeated lookups of the same group and a distinct `Arc` for different
// groups. This is the per-group analogue of the prior global
// `watchlist_reorder_lock` and is the key invariant that lets the map
// lock be released before any slow OpenD I/O without losing same-group
// serialization.
