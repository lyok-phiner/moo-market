use std::{fs, path::PathBuf, time::Duration};

use moo::{
    ipc::{read_framed_message, write_framed_message, IpcCodec, IpcMessage},
    tui::ipc::{build_ensure_basic_quote_request, build_subscribe_events_request, TuiLiveUpdate},
    FeedDataStatus, IpcRequest, IpcResponse, JsonIpcCodec, Market, MarketDataFeed, QuoteView,
    Security, SymbolDisplay, SymbolFeedStatus, SymbolView,
};
use tokio::net::{UnixListener, UnixStream};

fn temp_socket_path(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("time")
        .as_nanos();
    std::env::temp_dir().join(format!(
        "moo-phase284-{}-{nanos}-{name}.sock",
        std::process::id()
    ))
}

fn us_aapl() -> Security {
    Security::new(Market::Us, "AAPL")
}

fn us_nvda() -> Security {
    Security::new(Market::Us, "NVDA")
}

fn symbol_view(symbol: Security, price: &str, update_time: &str) -> SymbolView {
    SymbolView {
        display: SymbolDisplay {
            market: match symbol.market {
                Market::Us => "US".to_string(),
                Market::Hk => "HK".to_string(),
                Market::Cn => "CN".to_string(),
                Market::Unknown(ref value) => value.clone(),
            },
            code: symbol.code.clone(),
            name: Some(symbol.code.clone()),
            label: format!("US.{}", symbol.code),
        },
        symbol,
        quote: Some(QuoteView {
            last_price: Some(price.to_string()),
            open_price: Some("100.000000".to_string()),
            high_price: Some("103.000000".to_string()),
            low_price: Some("99.000000".to_string()),
            prev_close_price: Some("100.000000".to_string()),
            volume: Some(12345),
            turnover: Some("1234500.000000".to_string()),
            change: Some("2.000000".to_string()),
            change_rate: Some("2.000000".to_string()),
            update_time: Some(update_time.to_string()),
        }),
        feed_status: SymbolFeedStatus {
            basic_quote: FeedDataStatus::Live,
            order_book: FeedDataStatus::NotRequested,
            ticker: FeedDataStatus::NotRequested,
            timeline: FeedDataStatus::NotRequested,
            kline: Vec::new(),
        },
        freshness: None,
        warnings: Vec::new(),
    }
}

async fn read_request(stream: &mut UnixStream) -> IpcRequest {
    let codec = JsonIpcCodec;
    let bytes = read_framed_message(stream, moo::ipc::DEFAULT_MAX_FRAME_LEN)
        .await
        .expect("read request");
    match codec.decode(&bytes).expect("decode") {
        IpcMessage::Request(request) => request,
        other => panic!("unexpected message: {other:?}"),
    }
}

async fn write_message(stream: &mut UnixStream, message: IpcMessage) {
    let codec = JsonIpcCodec;
    let bytes = codec.encode(&message).expect("encode");
    write_framed_message(stream, &bytes).await.expect("write");
}

async fn reply_to_relative_strength_request(stream: &mut UnixStream, expected: &[Security]) {
    let request = read_request(stream).await;
    let IpcRequest::EnsureRelativeStrengthK1m {
        request_id,
        securities,
    } = request
    else {
        panic!("expected EnsureRelativeStrengthK1m, got {request:?}");
    };
    assert_eq!(securities, expected);
    write_message(
        stream,
        IpcMessage::Response(IpcResponse::KlineHistory {
            request_id,
            results: Vec::new(),
        }),
    )
    .await;
}

async fn expect_live_update(updates: &moo::tui::ipc::TuiLiveUpdates) -> TuiLiveUpdate {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match updates.try_recv() {
                Ok(update) => return update,
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    panic!("live update channel disconnected")
                }
            }
        }
    })
    .await
    .expect("live update timeout")
}

#[tokio::test]
async fn live_session_reconnects_and_reensures_visible_basic_quote_leases() {
    let socket = temp_socket_path("reconnect");
    let listener = UnixListener::bind(&socket).expect("bind");
    let updates = moo::tui::ipc_live::start_live_watchlist_updates(
        socket.to_string_lossy().to_string(),
        JsonIpcCodec,
        1,
        vec![us_aapl()],
        vec![us_aapl()],
        std::collections::BTreeSet::new(),
        Security::new(Market::Us, "QQQ"),
        0,
        String::new(),
        false,
    );

    let (mut first, _) = listener.accept().await.expect("first accept");
    assert!(matches!(
        read_request(&mut first).await,
        IpcRequest::SubscribeEvents { .. }
    ));
    write_message(
        &mut first,
        IpcMessage::Response(IpcResponse::EventsSubscribed { request_id: None }),
    )
    .await;
    assert!(matches!(
        read_request(&mut first).await,
        IpcRequest::EnsureSymbolFeeds { symbol, feeds, .. }
            if symbol == us_aapl() && feeds == vec![MarketDataFeed::BasicQuote]
    ));
    write_message(
        &mut first,
        IpcMessage::Response(IpcResponse::SymbolFeedsAck {
            request_id: None,
            symbol: us_aapl(),
            feeds: vec![MarketDataFeed::BasicQuote],
            view: symbol_view(us_aapl(), "101.000000", "t1"),
        }),
    )
    .await;
    assert!(matches!(
        expect_live_update(&updates).await,
        TuiLiveUpdate::InitialSymbolView(_)
    ));
    reply_to_relative_strength_request(&mut first, &[us_aapl(), Security::new(Market::Us, "QQQ")])
        .await;
    assert!(matches!(
        expect_live_update(&updates).await,
        TuiLiveUpdate::KlineHistory(results) if results.is_empty()
    ));
    assert!(matches!(
        expect_live_update(&updates).await,
        TuiLiveUpdate::Connected
    ));
    drop(first);
    assert!(matches!(
        expect_live_update(&updates).await,
        TuiLiveUpdate::Reconnecting(message) if message.contains("live IPC read error")
    ));

    let (mut second, _) = listener.accept().await.expect("second accept");
    assert!(matches!(
        read_request(&mut second).await,
        IpcRequest::SubscribeEvents { .. }
    ));
    write_message(
        &mut second,
        IpcMessage::Response(IpcResponse::EventsSubscribed { request_id: None }),
    )
    .await;
    assert!(matches!(
        read_request(&mut second).await,
        IpcRequest::EnsureSymbolFeeds { symbol, feeds, .. }
            if symbol == us_aapl() && feeds == vec![MarketDataFeed::BasicQuote]
    ));
    write_message(
        &mut second,
        IpcMessage::Response(IpcResponse::SymbolFeedsAck {
            request_id: None,
            symbol: us_aapl(),
            feeds: vec![MarketDataFeed::BasicQuote],
            view: symbol_view(us_aapl(), "102.000000", "t2"),
        }),
    )
    .await;
    assert!(matches!(
        expect_live_update(&updates).await,
        TuiLiveUpdate::InitialSymbolView(view)
            if view.quote.as_ref().unwrap().last_price.as_deref() == Some("102.000000")
    ));
    reply_to_relative_strength_request(&mut second, &[us_aapl(), Security::new(Market::Us, "QQQ")])
        .await;
    assert!(matches!(
        expect_live_update(&updates).await,
        TuiLiveUpdate::KlineHistory(results) if results.is_empty()
    ));
    assert!(matches!(
        expect_live_update(&updates).await,
        TuiLiveUpdate::Connected
    ));

    drop(updates);
    fs::remove_file(socket).ok();
}

#[tokio::test]
async fn live_session_ensures_each_visible_symbol_once_per_connection() {
    let socket = temp_socket_path("visible-symbols");
    let listener = UnixListener::bind(&socket).expect("bind");
    let updates = moo::tui::ipc_live::start_live_watchlist_updates(
        socket.to_string_lossy().to_string(),
        JsonIpcCodec,
        1,
        vec![us_aapl(), us_nvda()],
        vec![us_aapl(), us_nvda()],
        std::collections::BTreeSet::new(),
        Security::new(Market::Us, "QQQ"),
        0,
        String::new(),
        false,
    );

    let (mut stream, _) = listener.accept().await.expect("accept");
    assert!(matches!(
        read_request(&mut stream).await,
        IpcRequest::SubscribeEvents { .. }
    ));
    write_message(
        &mut stream,
        IpcMessage::Response(IpcResponse::EventsSubscribed { request_id: None }),
    )
    .await;

    let first = read_request(&mut stream).await;
    write_message(
        &mut stream,
        IpcMessage::Response(IpcResponse::SymbolFeedsAck {
            request_id: None,
            symbol: us_aapl(),
            feeds: vec![MarketDataFeed::BasicQuote],
            view: symbol_view(us_aapl(), "101.000000", "t1"),
        }),
    )
    .await;
    let second = read_request(&mut stream).await;
    write_message(
        &mut stream,
        IpcMessage::Response(IpcResponse::SymbolFeedsAck {
            request_id: None,
            symbol: us_nvda(),
            feeds: vec![MarketDataFeed::BasicQuote],
            view: symbol_view(us_nvda(), "201.000000", "t1"),
        }),
    )
    .await;
    let ensured = [first, second]
        .into_iter()
        .map(|request| match request {
            IpcRequest::EnsureSymbolFeeds { symbol, feeds, .. } => {
                assert_eq!(feeds, vec![MarketDataFeed::BasicQuote]);
                symbol
            }
            other => panic!("unexpected request: {other:?}"),
        })
        .collect::<Vec<_>>();
    assert_eq!(ensured, vec![us_aapl(), us_nvda()]);
    reply_to_relative_strength_request(
        &mut stream,
        &[us_aapl(), us_nvda(), Security::new(Market::Us, "QQQ")],
    )
    .await;

    assert!(matches!(
        expect_live_update(&updates).await,
        TuiLiveUpdate::InitialSymbolView(_)
    ));

    drop(updates);
    fs::remove_file(socket).ok();
}

#[test]
fn live_request_builders_do_not_use_snapshot_or_release_schema() {
    assert!(matches!(
        build_subscribe_events_request(),
        IpcRequest::SubscribeEvents { .. }
    ));
    match build_ensure_basic_quote_request(us_aapl(), 0) {
        IpcRequest::EnsureSymbolFeeds { symbol, feeds, .. } => {
            assert_eq!(symbol, us_aapl());
            assert_eq!(feeds, vec![MarketDataFeed::BasicQuote]);
        }
        other => panic!("unexpected request: {other:?}"),
    }
}

#[test]
fn ensure_rs_payload_hash_is_stable_and_deterministic() {
    use moo::tui::ipc::{build_ipc_payload_securities, hash_ensure_rs_payload};
    use std::collections::BTreeSet;

    let subjects = vec![
        Security::new(Market::Us, "AAPL"),
        Security::new(Market::Us, "NVDA"),
    ];
    let plan_benchmarks: BTreeSet<Security> = BTreeSet::new();
    let benchmark = Security::new(Market::Us, "QQQ");

    let payload = build_ipc_payload_securities(subjects.clone(), &plan_benchmarks, &benchmark);
    let hash1 = hash_ensure_rs_payload(&payload);
    let hash2 = hash_ensure_rs_payload(&payload);
    assert_eq!(hash1, hash2, "payload hash must be deterministic");

    let payload2 = build_ipc_payload_securities(subjects, &plan_benchmarks, &benchmark);
    let hash3 = hash_ensure_rs_payload(&payload2);
    assert_eq!(hash1, hash3, "identical inputs must yield identical hash");
}

#[test]
fn ensure_rs_payload_hash_changes_with_membership() {
    use moo::tui::ipc::{build_ipc_payload_securities, hash_ensure_rs_payload};
    use std::collections::BTreeSet;

    let benchmarks: BTreeSet<Security> = BTreeSet::new();
    let benchmark = Security::new(Market::Us, "QQQ");

    let payload1 = build_ipc_payload_securities(
        vec![Security::new(Market::Us, "AAPL")],
        &benchmarks,
        &benchmark,
    );
    let hash1 = hash_ensure_rs_payload(&payload1);

    let payload2 = build_ipc_payload_securities(
        vec![
            Security::new(Market::Us, "AAPL"),
            Security::new(Market::Us, "NVDA"),
        ],
        &benchmarks,
        &benchmark,
    );
    let hash2 = hash_ensure_rs_payload(&payload2);

    assert_ne!(hash1, hash2, "membership change must change payload hash");
}

#[test]
fn ensure_rs_payload_hash_changes_with_benchmark_override() {
    use moo::tui::ipc::{build_ipc_payload_securities, hash_ensure_rs_payload};
    use std::collections::BTreeSet;

    let subjects = vec![Security::new(Market::Us, "AAPL")];

    let empty_benchmarks: BTreeSet<Security> = BTreeSet::new();
    let payload1 = build_ipc_payload_securities(
        subjects.clone(),
        &empty_benchmarks,
        &Security::new(Market::Us, "QQQ"),
    );
    let hash1 = hash_ensure_rs_payload(&payload1);

    let mut cibr_benchmarks: BTreeSet<Security> = BTreeSet::new();
    cibr_benchmarks.insert(Security::new(Market::Us, "CIBR"));
    let payload2 = build_ipc_payload_securities(
        subjects,
        &cibr_benchmarks,
        &Security::new(Market::Us, "QQQ"),
    );
    let hash2 = hash_ensure_rs_payload(&payload2);

    assert_ne!(
        hash1, hash2,
        "benchmark override change must change payload hash"
    );
}

#[tokio::test]
async fn skip_rs_ensure_suppresses_request_and_diag() {
    use moo::tui::ipc_live;

    let socket = temp_socket_path("skip-ensure");
    let listener = UnixListener::bind(&socket).expect("bind");
    let diag_path = temp_socket_path("skip-ensure-diag");
    // Delete so we start with a clean file.
    let _ = fs::remove_file(&diag_path);
    let diag_str = diag_path.to_string_lossy().to_string();

    let updates = ipc_live::start_live_watchlist_updates(
        socket.to_string_lossy().to_string(),
        JsonIpcCodec,
        1,
        vec![us_aapl()],
        vec![us_aapl()],
        std::collections::BTreeSet::new(),
        Security::new(Market::Us, "QQQ"),
        0,
        diag_str.clone(),
        true,
    );

    let (mut stream, _) = listener.accept().await.expect("accept");
    assert!(matches!(
        read_request(&mut stream).await,
        IpcRequest::SubscribeEvents { .. }
    ));
    write_message(
        &mut stream,
        IpcMessage::Response(IpcResponse::EventsSubscribed { request_id: None }),
    )
    .await;
    assert!(matches!(
        read_request(&mut stream).await,
        IpcRequest::EnsureSymbolFeeds { symbol, .. } if symbol == us_aapl()
    ));
    write_message(
        &mut stream,
        IpcMessage::Response(IpcResponse::SymbolFeedsAck {
            request_id: None,
            symbol: us_aapl(),
            feeds: vec![MarketDataFeed::BasicQuote],
            view: symbol_view(us_aapl(), "101.000000", "t1"),
        }),
    )
    .await;
    assert!(matches!(
        expect_live_update(&updates).await,
        TuiLiveUpdate::InitialSymbolView(_)
    ));

    assert!(matches!(
        expect_live_update(&updates).await,
        TuiLiveUpdate::Connected
    ));

    drop(updates);
    drop(stream);

    let diag_content = fs::read_to_string(&diag_path).unwrap_or_default();
    assert!(
        !diag_content.contains("RequestIssued"),
        "skip_rs_ensure=true must not emit RequestIssued diagnostics"
    );

    fs::remove_file(socket).ok();
    fs::remove_file(&diag_path).ok();
}
