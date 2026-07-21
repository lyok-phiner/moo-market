//! Category: Boundary + Governance.

#[path = "support/mod.rs"]
mod support;

use std::{collections::BTreeSet, fs, path::PathBuf};

use moo::{
    ipc::{IpcCodec, DEFAULT_MAX_FRAME_LEN},
    IpcEvent, IpcMessage, IpcRequest, JsonIpcCodec,
};
use support::FixtureLoader;

const REQUEST_BUDGET_BYTES: usize = 64 * 1024;
const RESPONSE_BUDGET_BYTES: usize = 8 * 1024 * 1024;
const EVENT_BUDGET_BYTES: usize = 2 * 1024 * 1024;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn message_source() -> String {
    fs::read_to_string(root().join("src/ipc/message.rs")).unwrap()
}

fn registry() -> String {
    fs::read_to_string(root().join("docs/ipc_contract_registry.toml")).unwrap()
}

fn enum_variants(source: &str, enum_name: &str) -> BTreeSet<String> {
    let start = source.find(&format!("pub enum {enum_name}")).unwrap();
    let open = source[start..].find('{').unwrap() + start;
    let mut depth = 1_i32;
    let mut end = open + 1;
    for (offset, character) in source[open + 1..].char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = open + 1 + offset;
                    break;
                }
            }
            _ => {}
        }
    }
    let body = &source[open + 1..end];
    let mut variants = BTreeSet::new();
    let mut nested = 0_i32;
    for line in body.lines() {
        let trimmed = line.trim();
        if nested == 0
            && !trimmed.is_empty()
            && !trimmed.starts_with('#')
            && !trimmed.starts_with("//")
        {
            let name = trimmed
                .split(|character: char| {
                    character == '{'
                        || character == '('
                        || character == ','
                        || character.is_whitespace()
                })
                .next()
                .unwrap();
            if name.chars().next().is_some_and(char::is_uppercase) {
                variants.insert(name.to_string());
            }
        }
        nested += line.matches('{').count() as i32;
        nested -= line.matches('}').count() as i32;
    }
    variants
}

fn registered_names(section: &str) -> BTreeSet<String> {
    let marker = format!("[[{section}]]");
    let mut names = BTreeSet::new();
    let mut in_section = false;
    for line in registry().lines() {
        let line = line.trim();
        if line.starts_with("[[") {
            in_section = line == marker;
        } else if in_section {
            if let Some(value) = line.strip_prefix("name = \"") {
                names.insert(value.trim_end_matches('"').to_string());
            }
        }
    }
    names
}

fn encode(message: &IpcMessage) -> Vec<u8> {
    JsonIpcCodec.encode(message).unwrap()
}

#[test]
fn contract_registry_is_complete_for_all_variants() {
    let source = message_source();
    assert_eq!(
        enum_variants(&source, "IpcRequest"),
        registered_names("requests")
    );
    assert_eq!(
        enum_variants(&source, "IpcResponse"),
        registered_names("responses")
    );
    assert_eq!(
        enum_variants(&source, "IpcEvent"),
        registered_names("events")
    );
}

#[test]
fn dto_module_is_pure_data() {
    let source = message_source();
    for forbidden in [
        "impl IpcRequest",
        "impl IpcResponse",
        "impl IpcEvent",
        "tokio::",
        "std::fs",
        "UnixStream",
        "TcpStream",
        "ratatui",
        "crossterm",
        "sort_by(",
        "retain(",
        "sleep(",
    ] {
        assert!(!source.contains(forbidden), "IPC DTO contains {forbidden}");
    }
}

#[test]
fn ipc_boundary_has_no_opend_proto_or_terminal_types() {
    let source = message_source();
    for forbidden in [
        "crate::proto",
        "crate::opend",
        "prost::",
        "ratatui",
        "crossterm",
        "Frame<'",
        "Widget",
        "Style",
        "Color",
    ] {
        assert!(
            !source.contains(forbidden),
            "IPC contract leaks {forbidden}"
        );
    }
}

#[test]
fn version_one_fixtures_remain_decodable() {
    let json = FixtureLoader::new().read_to_string("ipc/get_status_v1.json");
    let message: IpcMessage = serde_json::from_str(json.trim()).unwrap();
    assert_eq!(
        message,
        IpcMessage::Request(IpcRequest::GetStatus {
            request_id: Some(7)
        })
    );
    assert_eq!(serde_json::to_string(&message).unwrap(), json.trim());
}

#[test]
fn event_schema_fixtures_remain_stable() {
    let json = FixtureLoader::new().read_to_string("ipc/heartbeat_event_v1.json");
    let message: IpcMessage = serde_json::from_str(json.trim()).unwrap();
    assert_eq!(
        message,
        IpcMessage::Event(IpcEvent::Heartbeat {
            unix_ms: 1_782_130_200_000
        })
    );
    assert_eq!(serde_json::to_string(&message).unwrap(), json.trim());
}

#[test]
fn current_codec_round_trips_each_envelope_kind() {
    let messages = [
        IpcMessage::Request(IpcRequest::GetStatus {
            request_id: Some(1),
        }),
        IpcMessage::Response(moo::IpcResponse::EventsSubscribed {
            request_id: Some(2),
        }),
        IpcMessage::Event(IpcEvent::Heartbeat { unix_ms: 3 }),
    ];
    for message in messages {
        let bytes = encode(&message);
        assert_eq!(JsonIpcCodec.decode(&bytes).unwrap(), message);
    }
}

#[test]
fn representative_message_sizes_stay_within_regression_budgets() {
    let request = IpcMessage::Request(IpcRequest::EnsureSymbolFeeds {
        request_id: Some(11),
        symbol: moo::Security::new(moo::Market::Us, "AAPL"),
        feeds: vec![
            moo::MarketDataFeed::BasicQuote,
            moo::MarketDataFeed::OrderBook,
            moo::MarketDataFeed::Ticker,
            moo::MarketDataFeed::Timeline,
            moo::MarketDataFeed::Kline {
                period: moo::KlinePeriod::Min1,
            },
        ],
    });
    let response = IpcMessage::Response(moo::IpcResponse::KlineHistory {
        request_id: Some(12),
        results: vec![moo::ipc::KlineHistoryResult {
            security: moo::Security::new(moo::Market::Us, "AAPL"),
            period: moo::KlinePeriod::Min1,
            status: moo::ipc::KlineHistoryStatus::Ready,
            candles: (0..1_000)
                .map(|index| moo::ipc::KlineCandleView {
                    security: moo::Security::new(moo::Market::Us, "AAPL"),
                    period: moo::KlinePeriod::Min1,
                    time_key: format!("2026-06-22 09:{:02}:00", index % 60),
                    open: 100.0,
                    high: 101.0,
                    low: 99.0,
                    close: 100.5,
                    volume: Some(1_000),
                    turnover: Some(100_500.0),
                    is_blank: false,
                    update_time: None,
                })
                .collect(),
            message: None,
        }],
    });
    let event = IpcMessage::Event(IpcEvent::KlineUpdated {
        candle: moo::ipc::KlineCandleView {
            security: moo::Security::new(moo::Market::Us, "AAPL"),
            period: moo::KlinePeriod::Min1,
            time_key: "2026-06-22 09:31:00".into(),
            open: 100.0,
            high: 101.0,
            low: 99.0,
            close: 100.5,
            volume: Some(1_000),
            turnover: Some(100_500.0),
            is_blank: false,
            update_time: None,
        },
    });

    let request_len = encode(&request).len();
    let response_len = encode(&response).len();
    let event_len = encode(&event).len();
    assert!(request_len <= REQUEST_BUDGET_BYTES, "request={request_len}");
    assert!(
        response_len <= RESPONSE_BUDGET_BYTES,
        "response={response_len}"
    );
    assert!(event_len <= EVENT_BUDGET_BYTES, "event={event_len}");
    assert!(response_len <= DEFAULT_MAX_FRAME_LEN);
}

#[test]
fn version_policy_and_compatibility_matrix_are_explicit() {
    let registry = registry();
    for marker in [
        "protocol_version = 1",
        "minimum_compatible_version = 1",
        "release_model = \"coordinated\"",
        "max_frame_bytes = 16777216",
        "request_budget_bytes = 65536",
        "response_budget_bytes = 8388608",
        "event_budget_bytes = 2097152",
    ] {
        assert!(registry.contains(marker), "registry missing {marker}");
    }
    let governance = fs::read_to_string(root().join("docs/ipc_contract_governance.md")).unwrap();
    assert!(governance.contains("independent-release compatibility is not claimed"));
    assert!(governance.contains("Coordinated breaking"));
    assert!(governance.contains("Capability-gated"));
}

#[test]
fn event_stream_is_bounded_and_has_declared_backpressure_semantics() {
    let session = fs::read_to_string(root().join("src/ipc/session.rs")).unwrap();
    assert!(session.contains("mpsc::channel::<IpcMessage>(256)"));
    assert!(session.contains("try_send(IpcMessage::Event"));
    assert!(session.contains("dropping scoped IPC event due to outbound backpressure"));
    assert!(session.contains("RecvError::Lagged(skipped)"));
    assert!(session.contains("remove_subscriber(subscriber_id)"));

    let registry = registry();
    assert_eq!(registry.matches("delivery = \"best_effort\"").count(), 8);
    assert_eq!(registry.matches("persistence = \"none\"").count(), 8);
    assert_eq!(registry.matches("replay = \"none\"").count(), 8);
}

#[test]
fn ipc_boundary_ownership_audit_documents_matrices_risks_and_deferral() {
    let audit = fs::read_to_string(root().join("docs/ipc_boundary_ownership.md")).unwrap();
    for heading in [
        "## Request ownership matrix",
        "## Response ownership matrix",
        "## Event ownership matrix",
        "## Boundary leakage audit",
        "## Contract stability review",
        "## Safe future sequence",
        "## Rollback",
    ] {
        assert!(
            audit.contains(heading),
            "IPC boundary audit missing {heading}"
        );
    }
    for marker in [
        "Daemon/contract SCC",
        "OpenD protobuf",
        "operation-specific string-bearing v1 error responses",
        "Do not move types during this audit",
        "no on-wire negotiation",
        "does not alter the contract or runtime",
    ] {
        assert!(
            audit.contains(marker),
            "IPC boundary audit missing {marker}"
        );
    }
}

#[test]
fn no_duplicate_ipc_contract_type_names_exist_outside_message_module() {
    let names = [
        "IpcRequest",
        "IpcResponse",
        "IpcEvent",
        "IpcMessage",
        "KlineCandleView",
        "KlineHistoryResult",
        "KlineHistoryStatus",
    ];
    for area in ["src/daemon", "src/tui"] {
        for entry in walkdir(&root().join(area)) {
            let source = fs::read_to_string(&entry).unwrap();
            for name in names {
                assert!(
                    !source.contains(&format!("struct {name}"))
                        && !source.contains(&format!("enum {name}")),
                    "{} duplicates IPC DTO {name}",
                    entry.display()
                );
            }
        }
    }
}

fn walkdir(dir: &std::path::Path) -> Vec<PathBuf> {
    fn visit(dir: &std::path::Path, paths: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, paths);
            } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
                paths.push(path);
            }
        }
    }
    let mut paths = Vec::new();
    visit(dir, &mut paths);
    paths
}
