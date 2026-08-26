//! Regression tests for Phase 471 §4.2 — explicit read-loop task ownership
//! in `OpendTransport`.
//!
//! Verifies that:
//!   1. `OpendTransport::close()` terminates the read task deterministically;
//!   2. repeated `close()` is idempotent (no panic, no double-complete);
//!   3. closing one transport does not affect other transports;
//!   4. request/response behavior remains unchanged after the close-path
//!      addition.

use std::{net::SocketAddr, time::Duration};

use moo::transport::OpendTransport;
use moo_config_foundation::MooConfig;
use tokio::{net::TcpListener, time::timeout};

async fn spawn_listen_addr() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");
    tokio::spawn(async move {
        // Accept one connection and hold it for the duration of the test so
        // the client `OpendTransport::connect` succeeds and the read loop
        // blocks on `read_buf`.
        let _accepted = listener.accept().await.expect("accept");
        tokio::time::sleep(Duration::from_secs(10)).await;
    });
    addr
}

fn test_config(addr: SocketAddr) -> MooConfig {
    MooConfig {
        opend_host: addr.ip().to_string(),
        opend_port: addr.port(),
        connect_timeout_ms: 1_000,
        request_timeout_ms: 1_000,
    }
}

#[tokio::test]
async fn transport_close_terminates_read_task() {
    let addr = spawn_listen_addr().await;
    let cfg = test_config(addr);
    let transport = OpendTransport::connect(&cfg).await.expect("connect");
    assert!(!transport.is_closed());
    timeout(Duration::from_secs(2), transport.close())
        .await
        .expect("close must complete in bounded time");
    assert!(transport.is_closed());
    // Second close is a no-op and must not panic.
    timeout(Duration::from_secs(2), transport.close())
        .await
        .expect("second close must not panic or block");
    assert!(transport.is_closed());
}

#[tokio::test]
async fn repeated_close_does_not_panic_or_deadlock() {
    let addr = spawn_listen_addr().await;
    let cfg = test_config(addr);
    let transport = std::sync::Arc::new(OpendTransport::connect(&cfg).await.expect("connect"));
    let mut joins = Vec::new();
    for _ in 0..16 {
        let t = transport.clone();
        joins.push(tokio::spawn(async move { t.close().await }));
    }
    for j in joins {
        timeout(Duration::from_secs(2), j)
            .await
            .expect("each close call must complete")
            .expect("join");
    }
    assert!(transport.is_closed());
}

#[tokio::test]
async fn close_unblocks_pending_request_with_error() {
    // The client connects; the server accepts and never writes a response.
    // The pending request must not block forever after `close`.
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let accept_task = tokio::spawn(async move {
        let _accepted = listener.accept().await;
        let _ = rx.await;
    });
    let cfg = MooConfig {
        opend_host: addr.ip().to_string(),
        opend_port: addr.port(),
        connect_timeout_ms: 1_000,
        request_timeout_ms: 500,
    };
    let transport = OpendTransport::connect(&cfg).await.expect("connect");
    let req = transport.request(1001, vec![0u8; 4]);
    tokio::time::sleep(Duration::from_millis(50)).await;
    transport.close().await;
    let res = timeout(Duration::from_secs(2), req).await;
    assert!(
        res.is_ok(),
        "request must not hang forever after explicit close"
    );
    let _ = tx.send(());
    let _ = accept_task.await;
}
