use super::*;

fn test_symbol() -> Security {
    Security::new(crate::Market::Us, "TEST")
}

fn group(name: &str) -> WatchlistGroupName {
    WatchlistGroupName::new(name).unwrap()
}

// ── classify_transport_error ──────────────────────────────────────

#[test]
fn connect_refused_maps_to_connection_lost() {
    let err = IpcTransportError::Io {
        stage: IpcStage::Connect,
        kind: std::io::ErrorKind::ConnectionRefused,
        message: "refused".into(),
    };
    assert_eq!(
        classify_transport_error(&err),
        WatchlistFailureClass::ConnectionLost
    );
}

#[test]
fn connection_reset_maps_to_connection_lost() {
    let err = IpcTransportError::Io {
        stage: IpcStage::Read,
        kind: std::io::ErrorKind::ConnectionReset,
        message: "reset".into(),
    };
    assert_eq!(
        classify_transport_error(&err),
        WatchlistFailureClass::ConnectionLost
    );
}

#[test]
fn broken_pipe_maps_to_connection_lost() {
    let err = IpcTransportError::Io {
        stage: IpcStage::Write,
        kind: std::io::ErrorKind::BrokenPipe,
        message: "pipe".into(),
    };
    assert_eq!(
        classify_transport_error(&err),
        WatchlistFailureClass::ConnectionLost
    );
}

#[test]
fn unexpected_eof_maps_to_connection_lost() {
    let err = IpcTransportError::UnexpectedEof {
        stage: IpcStage::Read,
    };
    assert_eq!(
        classify_transport_error(&err),
        WatchlistFailureClass::ConnectionLost
    );
}

#[test]
fn decode_error_maps_to_protocol_error() {
    let err = IpcTransportError::Codec {
        stage: IpcStage::Decode,
        message: "bad json".into(),
    };
    assert_eq!(
        classify_transport_error(&err),
        WatchlistFailureClass::ProtocolError
    );
}

#[test]
fn unexpected_response_maps_to_protocol_error() {
    let err = IpcTransportError::UnexpectedResponse {
        detail: "got event".into(),
    };
    assert_eq!(
        classify_transport_error(&err),
        WatchlistFailureClass::ProtocolError
    );
}

// ── transport_error_to_outcome ────────────────────────────────────

#[test]
fn connect_refused_emits_connection_lost_outcome() {
    let err = IpcTransportError::Io {
        stage: IpcStage::Connect,
        kind: std::io::ErrorKind::ConnectionRefused,
        message: "refused".into(),
    };
    let sym = test_symbol();
    let outcome = transport_error_to_outcome(err, 42, sym, WatchlistModifyOperation::Add);
    assert!(matches!(
        outcome,
        WatchlistMutationOutcome::ConnectionLost {
            request_id: 42,
            stage: IpcStage::Connect,
            ..
        }
    ));
}

#[test]
fn eof_emits_connection_lost_outcome() {
    let err = IpcTransportError::UnexpectedEof {
        stage: IpcStage::Read,
    };
    let sym = test_symbol();
    let outcome = transport_error_to_outcome(err, 43, sym, WatchlistModifyOperation::MoveOut);
    assert!(matches!(
        outcome,
        WatchlistMutationOutcome::ConnectionLost {
            request_id: 43,
            stage: IpcStage::Read,
            ..
        }
    ));
}

#[test]
fn decode_error_emits_protocol_mismatch_outcome() {
    let err = IpcTransportError::Codec {
        stage: IpcStage::Decode,
        message: "bad".into(),
    };
    let sym = test_symbol();
    let outcome = transport_error_to_outcome(err, 44, sym, WatchlistModifyOperation::Add);
    assert!(matches!(
        outcome,
        WatchlistMutationOutcome::ProtocolMismatch { request_id: 44, .. }
    ));
}

// ── validate_success_response ─────────────────────────────────────

#[test]
fn valid_response_returns_group_name() {
    let gn = WatchlistGroupName::new("TestGroup").unwrap();
    let sym = test_symbol();
    let resp = IpcResponse::WatchlistModified {
        request_id: Some(100),
        group_name: gn.clone(),
        operation: WatchlistModifyOperation::Add,
        symbols: vec![sym.clone()],
        confirmed_order: vec![sym.clone()],
        fence: crate::WatchlistMutationFence {
            daemon_epoch: 1,
            mutation_id: 1,
            base_membership_generation: 1,
            confirmed_membership_generation: 2,
            base_connection_generation: 1,
            confirmed_connection_generation: 1,
        },
    };
    let result = validate_success_response(
        &resp,
        100,
        &sym,
        &group("TestGroup"),
        WatchlistModifyOperation::Add,
    );
    assert_eq!(result.unwrap().0.as_str(), "TestGroup");
}

#[test]
fn request_id_mismatch_returns_protocol_mismatch() {
    let gn = WatchlistGroupName::new("G").unwrap();
    let sym = test_symbol();
    let resp = IpcResponse::WatchlistModified {
        request_id: Some(999),
        group_name: gn,
        operation: WatchlistModifyOperation::Add,
        symbols: vec![sym.clone()],
        confirmed_order: vec![sym.clone()],
        fence: crate::WatchlistMutationFence {
            daemon_epoch: 1,
            mutation_id: 1,
            base_membership_generation: 1,
            confirmed_membership_generation: 2,
            base_connection_generation: 1,
            confirmed_connection_generation: 1,
        },
    };
    let result = validate_success_response(
        &resp,
        100,
        &sym,
        &group("RustTest"),
        WatchlistModifyOperation::Add,
    );
    assert!(matches!(
        result,
        Err(WatchlistMutationOutcome::ProtocolMismatch { .. })
    ));
}

#[test]
fn operation_mismatch_returns_protocol_mismatch() {
    let gn = WatchlistGroupName::new("G").unwrap();
    let sym = test_symbol();
    let resp = IpcResponse::WatchlistModified {
        request_id: Some(100),
        group_name: gn,
        operation: WatchlistModifyOperation::MoveOut,
        symbols: vec![sym.clone()],
        confirmed_order: vec![sym.clone()],
        fence: crate::WatchlistMutationFence {
            daemon_epoch: 1,
            mutation_id: 1,
            base_membership_generation: 1,
            confirmed_membership_generation: 2,
            base_connection_generation: 1,
            confirmed_connection_generation: 1,
        },
    };
    let result = validate_success_response(
        &resp,
        100,
        &sym,
        &group("RustTest"),
        WatchlistModifyOperation::Add,
    );
    assert!(matches!(
        result,
        Err(WatchlistMutationOutcome::ProtocolMismatch { .. })
    ));
}

#[test]
fn symbol_mismatch_returns_protocol_mismatch() {
    let gn = WatchlistGroupName::new("G").unwrap();
    let sym = test_symbol();
    let other_sym = Security::new(crate::Market::Us, "OTHER");
    let resp = IpcResponse::WatchlistModified {
        request_id: Some(100),
        group_name: gn,
        operation: WatchlistModifyOperation::Add,
        symbols: vec![other_sym],
        confirmed_order: vec![sym.clone()],
        fence: crate::WatchlistMutationFence {
            daemon_epoch: 1,
            mutation_id: 1,
            base_membership_generation: 1,
            confirmed_membership_generation: 2,
            base_connection_generation: 1,
            confirmed_connection_generation: 1,
        },
    };
    let result = validate_success_response(
        &resp,
        100,
        &sym,
        &group("RustTest"),
        WatchlistModifyOperation::Add,
    );
    assert!(matches!(
        result,
        Err(WatchlistMutationOutcome::ProtocolMismatch { .. })
    ));
}

#[test]
fn watchlist_error_response_returns_remote_error() {
    let sym = test_symbol();
    let resp = IpcResponse::WatchlistError {
        request_id: Some(100),
        message: "group not found".into(),
    };
    let result = validate_success_response(
        &resp,
        100,
        &sym,
        &group("RustTest"),
        WatchlistModifyOperation::Add,
    );
    assert!(matches!(
        result,
        Err(WatchlistMutationOutcome::RemoteError { .. })
    ));
}

// ── timeout vs connection_lost distinction ────────────────────────

#[test]
fn timeout_is_not_connection_lost() {
    // Timeout is a separate class from ConnectionLost
    assert_ne!(
        WatchlistFailureClass::Timeout,
        WatchlistFailureClass::ConnectionLost
    );
}

#[test]
fn remote_error_is_not_connection_lost() {
    assert_ne!(
        WatchlistFailureClass::RemoteError,
        WatchlistFailureClass::ConnectionLost
    );
}

#[test]
fn protocol_error_is_not_connection_lost() {
    assert_ne!(
        WatchlistFailureClass::ProtocolError,
        WatchlistFailureClass::ConnectionLost
    );
}

// ── allocator ─────────────────────────────────────────────────────

#[test]
fn allocator_increments() {
    let alloc = RequestIdAllocator::new(100);
    assert_eq!(alloc.next_id(), 100);
    assert_eq!(alloc.next_id(), 101);
    assert_eq!(alloc.next_id(), 102);
}

// ── fault-injection worker tests ─────────────────────────────────

#[test]
fn worker_connect_failure_emits_connection_lost() {
    let (outcome_tx, outcome_rx) = mpsc::channel();
    let cmd_tx = start_mutation_worker(outcome_tx, Duration::from_secs(2));
    let cmd = WatchlistMutationCommand {
        mutation_id: 1,
        base_membership_generation: 1,
        base_connection_generation: 1,
        request_id: 1,
        symbol: test_symbol(),
        group_name: group("RustTest"),
        operation: WatchlistModifyOperation::Add,
        socket_path: "/tmp/moo-nonexistent-socket-335".into(),
    };
    cmd_tx.send(cmd).unwrap();
    let outcome = outcome_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(
        matches!(outcome, WatchlistMutationOutcome::ConnectionLost { .. }),
        "expected ConnectionLost, got {outcome:?}"
    );
}

#[test]
fn worker_read_eof_emits_connection_lost() {
    // Create a socket that accepts then immediately closes
    let dir = tempfile::tempdir().unwrap();
    let sock_path = dir.path().join("eof.sock");
    let sock_str = sock_path.to_str().unwrap().to_string();
    let sock_str2 = sock_str.clone();

    let server_handle = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let listener = tokio::net::UnixListener::bind(&sock_str2).unwrap();
            let (stream, _) = listener.accept().await.unwrap();
            // Read the request bytes but close without responding
            let (mut rd, _wr) = stream.into_split();
            let mut buf = [0u8; 4096];
            let _ = tokio::io::AsyncReadExt::read(&mut rd, &mut buf).await;
            drop(rd);
        });
    });

    // Give server time to bind
    std::thread::sleep(Duration::from_millis(100));

    let (outcome_tx, outcome_rx) = mpsc::channel();
    let cmd_tx = start_mutation_worker(outcome_tx, Duration::from_secs(5));
    let cmd = WatchlistMutationCommand {
        mutation_id: 1,
        base_membership_generation: 1,
        base_connection_generation: 1,
        request_id: 2,
        symbol: test_symbol(),
        group_name: group("RustTest"),
        operation: WatchlistModifyOperation::Add,
        socket_path: sock_str,
    };
    cmd_tx.send(cmd).unwrap();
    let outcome = outcome_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    server_handle.join().unwrap();
    assert!(
        matches!(outcome, WatchlistMutationOutcome::ConnectionLost { .. }),
        "expected ConnectionLost, got {outcome:?}"
    );
}

#[test]
fn worker_decode_failure_emits_protocol_mismatch() {
    // Create a socket that accepts, reads, and sends garbage
    let dir = tempfile::tempdir().unwrap();
    let sock_path = dir.path().join("garbage.sock");
    let sock_str = sock_path.to_str().unwrap().to_string();
    let sock_str2 = sock_str.clone();

    let server_handle = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let listener = tokio::net::UnixListener::bind(&sock_str2).unwrap();
            let (stream, _) = listener.accept().await.unwrap();
            let (mut rd, mut wr) = stream.into_split();
            // Read one complete incoming frame before replying.
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let frame_len = rd.read_u32().await.unwrap() as usize;
            let mut frame = vec![0u8; frame_len];
            rd.read_exact(&mut frame).await.unwrap();
            // Write garbage frame: length 5, then "hello"
            wr.write_u32(5).await.unwrap();
            wr.write_all(b"hello").await.unwrap();
            wr.flush().await.unwrap();
        });
    });

    std::thread::sleep(Duration::from_millis(100));

    let (outcome_tx, outcome_rx) = mpsc::channel();
    let cmd_tx = start_mutation_worker(outcome_tx, Duration::from_secs(5));
    let cmd = WatchlistMutationCommand {
        mutation_id: 1,
        base_membership_generation: 1,
        base_connection_generation: 1,
        request_id: 3,
        symbol: test_symbol(),
        group_name: group("RustTest"),
        operation: WatchlistModifyOperation::Add,
        socket_path: sock_str,
    };
    cmd_tx.send(cmd).unwrap();
    let outcome = outcome_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    server_handle.join().unwrap();
    assert!(
        matches!(outcome, WatchlistMutationOutcome::ProtocolMismatch { .. }),
        "expected ProtocolMismatch, got {outcome:?}"
    );
}

#[test]
fn worker_remote_error_emits_remote_error() {
    // Create a socket that sends a WatchlistError response
    let dir = tempfile::tempdir().unwrap();
    let sock_path = dir.path().join("remote_err.sock");
    let sock_str = sock_path.to_str().unwrap().to_string();
    let sock_str2 = sock_str.clone();

    let server_handle = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            use crate::ipc::{IpcCodec, JsonIpcCodec};
            let listener = tokio::net::UnixListener::bind(&sock_str2).unwrap();
            let (stream, _) = listener.accept().await.unwrap();
            let (mut rd, mut wr) = stream.into_split();
            // Read the incoming frame
            let _ =
                crate::ipc::read_framed_message(&mut rd, crate::ipc::DEFAULT_MAX_FRAME_LEN).await;
            // Write an error response
            let codec = JsonIpcCodec;
            let resp = crate::IpcMessage::Response(IpcResponse::WatchlistError {
                request_id: Some(4),
                message: "group not found".into(),
            });
            let bytes = codec.encode(&resp).unwrap();
            crate::ipc::write_framed_message(&mut wr, &bytes)
                .await
                .unwrap();
        });
    });

    std::thread::sleep(Duration::from_millis(100));

    let (outcome_tx, outcome_rx) = mpsc::channel();
    let cmd_tx = start_mutation_worker(outcome_tx, Duration::from_secs(5));
    let cmd = WatchlistMutationCommand {
        mutation_id: 1,
        base_membership_generation: 1,
        base_connection_generation: 1,
        request_id: 4,
        symbol: test_symbol(),
        group_name: group("RustTest"),
        operation: WatchlistModifyOperation::Add,
        socket_path: sock_str,
    };
    cmd_tx.send(cmd).unwrap();
    let outcome = outcome_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    server_handle.join().unwrap();
    assert!(
        matches!(outcome, WatchlistMutationOutcome::RemoteError { .. }),
        "expected RemoteError, got {outcome:?}"
    );
}

#[test]
fn worker_success_emits_success_with_group_name() {
    let dir = tempfile::tempdir().unwrap();
    let sock_path = dir.path().join("success.sock");
    let sock_str = sock_path.to_str().unwrap().to_string();
    let sock_str2 = sock_str.clone();
    let sym = test_symbol();
    let sym2 = sym.clone();

    let server_handle = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            use crate::ipc::{IpcCodec, JsonIpcCodec};
            let listener = tokio::net::UnixListener::bind(&sock_str2).unwrap();
            let (stream, _) = listener.accept().await.unwrap();
            let (mut rd, mut wr) = stream.into_split();
            let _ =
                crate::ipc::read_framed_message(&mut rd, crate::ipc::DEFAULT_MAX_FRAME_LEN).await;
            let codec = JsonIpcCodec;
            let gn = WatchlistGroupName::new("MyGroup").unwrap();
            let resp = crate::IpcMessage::Response(IpcResponse::WatchlistModified {
                request_id: Some(5),
                group_name: gn,
                operation: WatchlistModifyOperation::Add,
                confirmed_order: vec![sym2.clone()],
                fence: crate::WatchlistMutationFence {
                    daemon_epoch: 1,
                    mutation_id: 1,
                    base_membership_generation: 1,
                    confirmed_membership_generation: 2,
                    base_connection_generation: 1,
                    confirmed_connection_generation: 1,
                },
                symbols: vec![sym2],
            });
            let bytes = codec.encode(&resp).unwrap();
            crate::ipc::write_framed_message(&mut wr, &bytes)
                .await
                .unwrap();
        });
    });

    std::thread::sleep(Duration::from_millis(100));

    let (outcome_tx, outcome_rx) = mpsc::channel();
    let cmd_tx = start_mutation_worker(outcome_tx, Duration::from_secs(5));
    let cmd = WatchlistMutationCommand {
        mutation_id: 1,
        base_membership_generation: 1,
        base_connection_generation: 1,
        request_id: 5,
        symbol: sym,
        group_name: group("MyGroup"),
        operation: WatchlistModifyOperation::Add,
        socket_path: sock_str,
    };
    cmd_tx.send(cmd).unwrap();
    let outcome = outcome_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    server_handle.join().unwrap();
    match outcome {
        WatchlistMutationOutcome::Success { group_name, .. } => {
            assert_eq!(group_name.as_str(), "MyGroup");
        }
        other => panic!("expected Success, got {other:?}"),
    }
}
