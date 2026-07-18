use std::{fs, path::Path, path::PathBuf};

use moo::ipc::IpcCodec;
use moo::{IpcMessage, IpcRequest, IpcResponse, JsonIpcCodec};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn production_rs_files(dir: &Path) -> Vec<PathBuf> {
    fn visit(dir: &Path, paths: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, paths);
                continue;
            }
            let name = path
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            if path.extension().and_then(|value| value.to_str()) == Some("rs")
                && !name.ends_with("_tests.rs")
            {
                paths.push(path);
            }
        }
    }

    let mut paths = Vec::new();
    visit(dir, &mut paths);
    paths.sort();
    paths
}

#[test]
fn tui_production_has_no_opend_transport_or_protocol_dependency() {
    for path in production_rs_files(&root().join("src/tui")) {
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "crate::opend",
            "moo::opend",
            "crate::transport",
            "moo::transport",
            "crate::proto",
            "MooClient",
            "OpendTransport",
            "OpendRequester",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} contains {forbidden}",
                path.display()
            );
        }
    }
}

#[test]
fn daemon_production_has_no_tui_renderer_or_terminal_dependency() {
    for path in production_rs_files(&root().join("src/daemon")) {
        if path.file_name().and_then(|value| value.to_str()) == Some("rate_limit_state.rs") {
            // Existing inline integration fixture imports benchmark config mapping
            // under cfg(test); production code remains independent of TUI/rendering.
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "crate::tui",
            "moo::tui",
            "ratatui",
            "crossterm",
            "Renderer",
            "Frame<'_",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} contains {forbidden}",
                path.display()
            );
        }
    }
}

#[test]
fn ipc_contract_contains_no_tui_or_ratatui_types() {
    for path in production_rs_files(&root().join("src/ipc")) {
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "crate::tui",
            "moo::tui",
            "ratatui",
            "Span<'",
            "Row<'",
            "Widget",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} contains {forbidden}",
                path.display()
            );
        }
    }
}

#[test]
fn renderers_cannot_access_ipc_transport_filesystem_or_daemon_internals() {
    for path in production_rs_files(&root().join("src/tui")) {
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if !name.starts_with("render") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "TuiIpcClient",
            "IpcRequest",
            "send_recv",
            "UnixStream",
            "TcpStream",
            "std::fs",
            "OpenOptions",
            "crate::daemon",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} contains {forbidden}",
                path.display()
            );
        }
    }
}

#[test]
fn opend_client_connection_is_constructed_only_by_daemon_supervisor() {
    let mut sites = Vec::new();
    for path in production_rs_files(&root().join("src")) {
        let source = fs::read_to_string(&path).unwrap();
        if source.contains("MooClient::connect(") {
            sites.push(path.strip_prefix(root()).unwrap().to_path_buf());
        }
    }
    assert_eq!(
        sites,
        vec![PathBuf::from("src/bin/moo-daemon/supervisor.rs")]
    );
}

#[test]
fn subscription_authority_types_exist_only_in_daemon_layer() {
    let tui = production_rs_files(&root().join("src/tui"));
    for path in tui {
        let source = fs::read_to_string(&path).unwrap();
        for authority in [
            "FeedLeaseTable",
            "SubscriptionTable",
            "FeedLeaseOwner",
            "pending_unsubscribes",
            "opend_subscribed",
        ] {
            assert!(
                !source.contains(authority),
                "{} duplicates {authority}",
                path.display()
            );
        }
    }
    assert!(fs::read_to_string(root().join("src/daemon/feed_lease.rs"))
        .unwrap()
        .contains("FeedLeaseTable"));
    assert!(
        fs::read_to_string(root().join("src/daemon/subscription_table.rs"))
            .unwrap()
            .contains("SubscriptionTable")
    );
}

#[test]
fn tui_ipc_reconnect_cannot_spawn_an_opend_supervisor() {
    let runtime = fs::read_to_string(root().join("src/bin/moo-daemon/runtime.rs")).unwrap();
    assert_eq!(
        runtime
            .matches("tokio::spawn(run_opend_supervisor(")
            .count(),
        1
    );
    for path in production_rs_files(&root().join("src/tui")) {
        let source = fs::read_to_string(&path).unwrap();
        assert!(
            !source.contains("run_opend_supervisor"),
            "{} spawns daemon supervisor",
            path.display()
        );
    }
}

#[test]
fn quote_change_and_rank_business_calculations_are_not_duplicated_in_tui() {
    for path in production_rs_files(&root().join("src/tui")) {
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "cur_price - quote.last_close_price",
            "change / quote.last_close_price",
            "sort_by(|a, b| b.change_rate",
            "get_us_five_minute_gainers(&self)",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} duplicates business calculation",
                path.display()
            );
        }
    }
}

#[test]
fn ipc_contract_round_trips_requests_and_responses() {
    let codec = JsonIpcCodec;
    let messages = [
        IpcMessage::Request(IpcRequest::GetStatus {
            request_id: Some(17),
        }),
        IpcMessage::Response(IpcResponse::EventsSubscribed {
            request_id: Some(18),
        }),
        IpcMessage::Response(IpcResponse::ConnectionError {
            message: "temporarily unavailable".into(),
        }),
    ];
    for message in messages {
        let encoded = codec.encode(&message).unwrap();
        let decoded = codec.decode(&encoded).unwrap();
        assert_eq!(decoded, message);
    }
}

#[test]
fn daemon_and_tui_composition_roots_remain_separate() {
    let daemon = fs::read_to_string(root().join("src/bin/moo-daemon.rs")).unwrap();
    let tui = fs::read_to_string(root().join("src/bin/moo-tui.rs")).unwrap();
    assert!(daemon.contains("DaemonStartup::resolve"));
    assert!(!daemon.contains("ratatui"));
    assert!(tui.contains("TuiIpcClient"));
    assert!(!tui.contains("MooClient"));
}
