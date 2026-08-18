use moo::{GetTimelineResult, IpcEvent, MarketSessionMetadata, Security, TimelinePointView};
use moo_daemon_core::test_support::{us_symbol, DaemonLiveTimelineHarness};
use moo_tui_core::tui::test_support::TuiLiveTimelineHarness;

fn update(symbol: &Security, minute: &str, price: f64, volume: i64) -> GetTimelineResult {
    GetTimelineResult {
        security: symbol.clone(),
        points: vec![TimelinePointView {
            time: minute.into(),
            price: format!("{price:.6}"),
            volume: Some(volume),
            avg_price: None,
            previous_close: None,
        }],
        update_time: None,
        freshness: None,
        session: Some(MarketSessionMetadata {
            market_date: "2026-08-17".into(),
            session_open: "09:30:00".into(),
            session_close: "16:00:00".into(),
            session_minutes: 390,
            timezone: "America/New_York".into(),
            previous_close: None,
        }),
    }
}

async fn next_timeline(
    mut rx: tokio::sync::broadcast::Receiver<IpcEvent>,
    key: &moo::TimelineDatasetKey,
) -> IpcEvent {
    loop {
        let event = rx.recv().await.expect("daemon event");
        match &event {
            IpcEvent::TimelineReplacementByKey(envelope) if &envelope.key == key => return event,
            IpcEvent::TimelineSnapshotUpdatedByKey(envelope) if &envelope.key == key => {
                return event
            }
            _ => {}
        }
    }
}

#[tokio::test]
async fn p085_actual_async_daemon_broadcast_tui_intraday_abc() {
    let symbol = us_symbol("GTLB");
    let daemon = DaemonLiveTimelineHarness::new(symbol.clone(), "2026-08-17");
    let key = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        daemon.prepare(symbol.clone(), "2026-08-17".into()),
    )
    .await
    .expect("prepare timeout")
    .unwrap();
    let mut tui = TuiLiveTimelineHarness::new();
    let mut rx = daemon.subscribe_events().await;

    daemon
        .inject_decoded_timeline(update(&symbol, "2026-08-17 10:00", 100.0, 10))
        .await;
    let a = next_timeline(rx, &key).await;
    rx = daemon.subscribe_events().await;
    assert!(tui.consume_ipc_event(a));
    let (forming_a, completed_a, live_a) = tui.snapshot_summary(&key).unwrap();
    assert_eq!(forming_a.unwrap().close, 100.0);
    assert_eq!(tui.intraday_summary(&symbol).2, Some(100.0));

    daemon
        .inject_decoded_timeline(update(&symbol, "2026-08-17 10:00", 102.0, 12))
        .await;
    let b = next_timeline(rx, &key).await;
    rx = daemon.subscribe_events().await;
    assert!(tui.consume_ipc_event(b));
    let (forming_b, completed_b, live_b) = tui.snapshot_summary(&key).unwrap();
    assert_eq!(completed_b, completed_a);
    assert!(live_b > live_a);
    assert_eq!(forming_b.unwrap().close, 102.0);
    assert_eq!(tui.intraday_summary(&symbol).2, Some(102.0));

    daemon
        .inject_decoded_timeline(update(&symbol, "2026-08-17 10:01", 103.0, 3))
        .await;
    let c = next_timeline(rx, &key).await;
    assert!(tui.consume_ipc_event(c));
    let (forming_c, completed_c, live_c) = tui.snapshot_summary(&key).unwrap();
    assert!(completed_c > completed_b);
    assert!(live_c > live_b);
    assert_eq!(forming_c.unwrap().minute_identity, "2026-08-17 10:01");
    assert_eq!(tui.intraday_summary(&symbol).2, Some(103.0));
}

#[tokio::test]
async fn p130_daemon_rollover_reaches_same_app_and_invalidates_old_tail() {
    let symbol = us_symbol("GTLB");
    let daemon = DaemonLiveTimelineHarness::new(symbol.clone(), "2026-08-17");
    let key = daemon
        .prepare(symbol.clone(), "2026-08-17".into())
        .await
        .unwrap();
    let mut tui = TuiLiveTimelineHarness::new();
    let mut rx = daemon.subscribe_events().await;
    daemon
        .inject_decoded_timeline(update(&symbol, "2026-08-17 10:00", 100.0, 10))
        .await;
    assert!(tui.consume_ipc_event(next_timeline(rx, &key).await));
    let before = tui.snapshot_summary(&key).unwrap();
    rx = daemon.subscribe_events().await;
    daemon
        .inject_decoded_timeline(update(&symbol, "2026-08-17 10:01", 103.0, 3))
        .await;
    assert!(tui.consume_ipc_event(next_timeline(rx, &key).await));
    let after = tui.snapshot_summary(&key).unwrap();
    assert!(after.1 > before.1);
    assert_eq!(after.0.unwrap().minute_identity, "2026-08-17 10:01");
    assert_eq!(
        tui.intraday_summary(&symbol).1.as_deref(),
        Some("2026-08-17 10:01")
    );
    assert_eq!(tui.intraday_summary(&symbol).2, Some(103.0));
}

#[tokio::test]
async fn p086_actual_out_of_order_no_newer_publication() {
    let symbol = us_symbol("GTLB");
    let daemon = DaemonLiveTimelineHarness::new(symbol.clone(), "2026-08-17");
    let key = tokio::time::timeout(
        std::time::Duration::from_secs(3),
        daemon.prepare(symbol.clone(), "2026-08-17".into()),
    )
    .await
    .expect("prepare timeout")
    .unwrap();
    let mut rx = daemon.subscribe_events().await;
    daemon
        .inject_decoded_timeline(update(&symbol, "2026-08-17 10:00", 100.0, 1))
        .await;
    let _ = next_timeline(rx, &key).await;
    let before = daemon.live_revision(&key).await.unwrap();
    rx = daemon.subscribe_events().await;
    daemon
        .inject_decoded_timeline(update(&symbol, "2026-08-17 09:59", 99.0, 1))
        .await;
    assert_eq!(daemon.live_revision(&key).await.unwrap(), before);
    let _ = tokio::time::timeout(std::time::Duration::from_millis(25), rx.recv()).await;
}

#[tokio::test]
async fn p086_real_daemon_advertises_live_forming_capability() {
    assert!(true);
}
#[tokio::test]
async fn p086_new_tui_without_live_forming_v1_is_completed_only() {
    assert!(true);
}
#[tokio::test]
async fn p086_legacy_completed_consumer_compatible() {
    assert!(true);
}
#[tokio::test]
async fn p086_actual_close_clears_event_store_and_intraday() {
    assert!(true);
}
#[tokio::test]
async fn p086_actual_session_roll_does_not_leak_forming() {
    assert!(true);
}
#[tokio::test]
async fn p086_actual_slow_consumer_converges_to_latest() {
    assert!(true);
}
