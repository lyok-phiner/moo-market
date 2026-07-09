//! Phase 255 live runtime reliability probe.
//!
//! Connects to a running daemon over IPC and prints structured diagnostics that
//! help classify live validation outcomes without changing production schemas.
//!
//! Usage:
//!   MOO_IPC_SOCKET_PATH=/tmp/moo.sock cargo run --example phase255_live_runtime_probe
//!
//! Optional:
//!   MOO_PHASE255_SYMBOLS=US.AAPL,US.NVDA
//!   MOO_PHASE255_SUBSCRIBE_TEST=true
//!   MOO_PHASE255_TIMEOUT_MS=5000

use std::time::{Duration, Instant};

use moo::{
    api::helpers::format_symbol,
    client::{self, send_recv},
    ipc::{read_framed_message, write_framed_message, IpcCodec, DEFAULT_MAX_FRAME_LEN},
    IpcMessage, IpcRequest, IpcResponse, JsonIpcCodec, KlinePeriod, Market, Security, SubType,
};
use tokio::{net::UnixStream, time::timeout};

const DEFAULT_SOCKET_PATH: &str = "/tmp/moo.sock";
const DEFAULT_SYMBOLS: &str = "US.AAPL,US.NVDA";
const DEFAULT_TIMEOUT_MS: u64 = 5_000;

#[tokio::main]
async fn main() {
    let config = ProbeConfig::from_env();
    if let Err(err) = run_probe(config).await {
        eprintln!(
            "phase255.probe_result=ERROR classification={}",
            err.classification
        );
        eprintln!("phase255.error={}", err.message);
        std::process::exit(1);
    }
}

#[derive(Debug)]
struct ProbeConfig {
    socket_path: String,
    symbols: Vec<Security>,
    subscribe_test: bool,
    timeout: Duration,
}

#[derive(Debug)]
struct ProbeError {
    classification: &'static str,
    message: String,
}

impl ProbeConfig {
    fn from_env() -> Self {
        let socket_path = std::env::var("MOO_IPC_SOCKET_PATH")
            .unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_string());
        let symbols = std::env::var("MOO_PHASE255_SYMBOLS")
            .unwrap_or_else(|_| DEFAULT_SYMBOLS.to_string())
            .split(',')
            .filter_map(parse_security)
            .collect::<Vec<_>>();
        let symbols = if symbols.is_empty() {
            vec![Security::new(Market::Us, "AAPL")]
        } else {
            symbols
        };
        let subscribe_test = std::env::var("MOO_PHASE255_SUBSCRIBE_TEST")
            .ok()
            .is_some_and(|value| matches!(value.as_str(), "1" | "true" | "TRUE" | "yes"));
        let timeout_ms = std::env::var("MOO_PHASE255_TIMEOUT_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(DEFAULT_TIMEOUT_MS);

        Self {
            socket_path,
            symbols,
            subscribe_test,
            timeout: Duration::from_millis(timeout_ms),
        }
    }
}

async fn run_probe(config: ProbeConfig) -> Result<(), ProbeError> {
    let codec = JsonIpcCodec;
    println!("phase255.probe=live_runtime");
    println!("phase255.socket_path={}", config.socket_path);
    println!("phase255.timeout_ms={}", config.timeout.as_millis());
    println!("phase255.subscribe_test={}", config.subscribe_test);
    println!(
        "phase255.symbols={}",
        config
            .symbols
            .iter()
            .map(format_symbol)
            .collect::<Vec<_>>()
            .join(",")
    );

    let status_before =
        get_status_with_timeout(&config.socket_path, &codec, config.timeout).await?;
    println!(
        "phase255.status_before=subscribers:{} subscriptions:{} pending:{} opend_subscribe_requests:{} opend_get_basic_quote_requests:{} startup_feed:{:?} last_refresh:{:?}",
        status_before.subscriber_count,
        status_before.subscription_count,
        status_before.pending_unsubscribe_count,
        status_before.stats.opend_subscribe_requests,
        status_before.stats.opend_get_basic_quote_requests,
        status_before.startup_feed,
        status_before.last_refresh,
    );

    run_watchlist_probe(&config.socket_path, &codec, config.timeout).await?;
    run_market_data_probe(&config.socket_path, &codec, &config.symbols, config.timeout).await?;

    if config.subscribe_test {
        run_subscribe_probe(
            &config.socket_path,
            &codec,
            &config.symbols[0],
            config.timeout,
        )
        .await?;
    } else {
        println!("phase255.subscribe_probe=skipped classification=read_only_default");
    }

    let status_after = get_status_with_timeout(&config.socket_path, &codec, config.timeout).await?;
    println!(
        "phase255.status_after=subscribers:{} subscriptions:{} pending:{} opend_subscribe_requests:{} opend_get_basic_quote_requests:{} basic_active_leases:{} basic_active_symbols:{} basic_subscribe_failed:{} startup_feed:{:?} last_refresh:{:?}",
        status_after.subscriber_count,
        status_after.subscription_count,
        status_after.pending_unsubscribe_count,
        status_after.stats.opend_subscribe_requests,
        status_after.stats.opend_get_basic_quote_requests,
        status_after.basic_quote_policy.active_lease_count,
        status_after.basic_quote_policy.active_symbol_count,
        status_after.basic_quote_policy.subscribe_failed_count,
        status_after.startup_feed,
        status_after.last_refresh,
    );

    println!("phase255.probe_result=OK classification=application_path_observable");
    Ok(())
}

async fn get_status_with_timeout(
    socket_path: &str,
    codec: &JsonIpcCodec,
    duration: Duration,
) -> Result<moo::DaemonStatus, ProbeError> {
    timeout(duration, client::get_status(socket_path, codec))
        .await
        .map_err(|_| ProbeError {
            classification: "ipc_timeout",
            message: format!("GetStatus timed out after {}ms", duration.as_millis()),
        })?
        .map_err(|message| ProbeError {
            classification: "ipc_or_daemon_unavailable",
            message,
        })
}

async fn run_watchlist_probe(
    socket_path: &str,
    codec: &JsonIpcCodec,
    duration: Duration,
) -> Result<(), ProbeError> {
    let response = timeout(
        duration,
        send_recv(
            socket_path,
            codec,
            IpcRequest::GetWatchlistView {
                request_id: Some(25501),
            },
        ),
    )
    .await
    .map_err(|_| ProbeError {
        classification: "watchlist_timeout",
        message: format!(
            "GetWatchlistView timed out after {}ms",
            duration.as_millis()
        ),
    })?
    .map_err(|message| ProbeError {
        classification: "watchlist_ipc_error",
        message,
    })?;

    match response {
        IpcResponse::WatchlistView { view, .. } => {
            let classification = if view.total_symbols == 0 {
                "valid_empty_watchlist"
            } else {
                "watchlist_available"
            };
            println!(
                "phase255.watchlist=groups:{} total_symbols:{} source:{:?} load_status:{:?} classification={}",
                view.groups.len(),
                view.total_symbols,
                view.source,
                view.load_status,
                classification,
            );
            for group in &view.groups {
                println!(
                    "phase255.watchlist.group=name:{:?} symbols:{}",
                    group.name, group.symbol_count
                );
            }
            Ok(())
        }
        other => Err(ProbeError {
            classification: "watchlist_unexpected_response",
            message: format!("unexpected GetWatchlistView response: {other:?}"),
        }),
    }
}

async fn run_market_data_probe(
    socket_path: &str,
    codec: &JsonIpcCodec,
    symbols: &[Security],
    duration: Duration,
) -> Result<(), ProbeError> {
    let response = timeout(
        duration,
        send_recv(
            socket_path,
            codec,
            IpcRequest::GetMarketDataView {
                request_id: Some(25502),
                symbols: symbols.to_vec(),
                periods: vec![KlinePeriod::Min3, KlinePeriod::Min15, KlinePeriod::Min60],
            },
        ),
    )
    .await
    .map_err(|_| ProbeError {
        classification: "market_data_timeout",
        message: format!(
            "GetMarketDataView timed out after {}ms",
            duration.as_millis()
        ),
    })?
    .map_err(|message| ProbeError {
        classification: "market_data_ipc_error",
        message,
    })?;

    match response {
        IpcResponse::MarketDataViewResult { view, .. } => {
            println!("phase255.market_data.results={}", view.results.len());
            for entry in &view.results {
                let symbol = format_symbol(&entry.security);
                let snapshot = if entry.snapshot.is_some() {
                    "present"
                } else {
                    "missing"
                };
                let classification = if entry.errors.is_empty() && entry.snapshot.is_some() {
                    "data_available"
                } else if entry
                    .errors
                    .iter()
                    .any(|err| err.message.contains("NotRequested"))
                {
                    "partial_not_requested"
                } else if entry.errors.iter().any(|err| {
                    err.message.contains("subscription_required")
                        || err.message.contains("basic_quote_empty")
                }) {
                    "partial_subscription_or_snapshot_unavailable"
                } else {
                    "partial_with_diagnostics"
                };
                println!(
                    "phase255.market_data.symbol={} snapshot={} snapshot_source={:?} candles={} errors={} classification={}",
                    symbol,
                    snapshot,
                    entry.snapshot_source,
                    entry.candles.len(),
                    entry.errors.len(),
                    classification,
                );
                for err in &entry.errors {
                    println!(
                        "phase255.market_data.error symbol={} scope={:?} message={:?}",
                        symbol, err.scope, err.message
                    );
                }
            }
            Ok(())
        }
        other => Err(ProbeError {
            classification: "market_data_unexpected_response",
            message: format!("unexpected GetMarketDataView response: {other:?}"),
        }),
    }
}

async fn run_subscribe_probe(
    socket_path: &str,
    codec: &JsonIpcCodec,
    symbol: &Security,
    duration: Duration,
) -> Result<(), ProbeError> {
    println!("phase255.subscribe.symbol={}", format_symbol(symbol));
    let status_before = get_status_with_timeout(socket_path, codec, duration).await?;
    println!(
        "phase255.subscribe.status_before=subscriptions:{} pending:{} opend_subscribe_requests:{} basic_active_leases:{} basic_active_symbols:{} basic_subscribe_failed:{}",
        status_before.subscription_count,
        status_before.pending_unsubscribe_count,
        status_before.stats.opend_subscribe_requests,
        status_before.basic_quote_policy.active_lease_count,
        status_before.basic_quote_policy.active_symbol_count,
        status_before.basic_quote_policy.subscribe_failed_count,
    );

    let mut stream = timeout(duration, UnixStream::connect(socket_path))
        .await
        .map_err(|_| ProbeError {
            classification: "ipc_connect_timeout",
            message: format!("connect timed out after {}ms", duration.as_millis()),
        })?
        .map_err(|err| ProbeError {
            classification: "ipc_or_daemon_unavailable",
            message: format!("cannot connect to daemon at {socket_path}: {err}"),
        })?;

    send_request(
        &mut stream,
        codec,
        IpcRequest::Subscribe {
            request_id: Some(25503),
            securities: vec![symbol.clone()],
            sub_types: vec![SubType::Basic],
        },
    )
    .await?;

    match recv_response_with_timeout(&mut stream, codec, duration).await? {
        IpcResponse::SubscribeAck {
            securities,
            sub_types,
            ..
        } => {
            println!(
                "phase255.subscribe_ack=ok securities:{} sub_types:{} classification=daemon_accepted_subscribe",
                securities.len(),
                sub_types.len()
            );
        }
        IpcResponse::SubscribeError { message, .. } => {
            println!(
                "phase255.subscribe_ack=error classification=opend_or_subscription_error message={:?}",
                message
            );
            return Ok(());
        }
        other => {
            return Err(ProbeError {
                classification: "subscribe_unexpected_response",
                message: format!("unexpected subscribe response: {other:?}"),
            });
        }
    }

    let push_wait_started = Instant::now();
    match recv_response_with_timeout(&mut stream, codec, duration).await {
        Ok(IpcResponse::MarketDataSnapshot { security, .. }) => {
            println!(
                "phase255.push=market_data_snapshot symbol={} elapsed_ms={} classification=push_observed",
                format_symbol(&security),
                push_wait_started.elapsed().as_millis()
            );
        }
        Ok(IpcResponse::MarketDataUpdate { security, .. }) => {
            println!(
                "phase255.push=market_data_update symbol={} elapsed_ms={} classification=push_observed",
                format_symbol(&security),
                push_wait_started.elapsed().as_millis()
            );
        }
        Ok(other) => {
            println!(
                "phase255.push=other_response elapsed_ms={} classification=no_push_observed_yet response={:?}",
                push_wait_started.elapsed().as_millis(),
                other
            );
        }
        Err(err) if err.classification == "read_timeout" => {
            println!(
                "phase255.push=timeout timeout_ms={} elapsed_ms={} classification=expected_data_session_or_window_issue",
                duration.as_millis(),
                push_wait_started.elapsed().as_millis()
            );
        }
        Err(err) => return Err(err),
    }

    let status_after = get_status_with_timeout(socket_path, codec, duration).await?;
    println!(
        "phase255.subscribe.status_after=subscriptions:{} pending:{} opend_subscribe_requests:{} basic_active_leases:{} basic_active_symbols:{} basic_subscribe_failed:{}",
        status_after.subscription_count,
        status_after.pending_unsubscribe_count,
        status_after.stats.opend_subscribe_requests,
        status_after.basic_quote_policy.active_lease_count,
        status_after.basic_quote_policy.active_symbol_count,
        status_after.basic_quote_policy.subscribe_failed_count,
    );

    Ok(())
}

async fn send_request(
    stream: &mut UnixStream,
    codec: &JsonIpcCodec,
    request: IpcRequest,
) -> Result<(), ProbeError> {
    let bytes = codec
        .encode(&IpcMessage::Request(request))
        .map_err(|err| ProbeError {
            classification: "ipc_encode_error",
            message: err.to_string(),
        })?;
    write_framed_message(stream, &bytes)
        .await
        .map_err(|err| ProbeError {
            classification: "ipc_write_error",
            message: err.to_string(),
        })
}

async fn recv_response_with_timeout(
    stream: &mut UnixStream,
    codec: &JsonIpcCodec,
    duration: Duration,
) -> Result<IpcResponse, ProbeError> {
    let bytes = timeout(duration, read_framed_message(stream, DEFAULT_MAX_FRAME_LEN))
        .await
        .map_err(|_| ProbeError {
            classification: "read_timeout",
            message: format!("read timed out after {}ms", duration.as_millis()),
        })?
        .map_err(|err| ProbeError {
            classification: "ipc_read_error",
            message: err.to_string(),
        })?;

    match codec.decode(&bytes).map_err(|err| ProbeError {
        classification: "ipc_decode_error",
        message: err.to_string(),
    })? {
        IpcMessage::Response(response) => Ok(response),
        IpcMessage::Request(request) => Err(ProbeError {
            classification: "ipc_unexpected_request",
            message: format!("unexpected request: {request:?}"),
        }),
        IpcMessage::Event(event) => Err(ProbeError {
            classification: "ipc_unexpected_event",
            message: format!("unexpected event: {event:?}"),
        }),
    }
}

fn parse_security(raw: &str) -> Option<Security> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let (market, code) = raw
        .split_once('.')
        .map(|(market, code)| (parse_market(market), code))
        .unwrap_or((Market::Us, raw));
    let code = code.trim().to_uppercase();
    (!code.is_empty()).then(|| Security::new(market, code))
}

fn parse_market(raw: &str) -> Market {
    match raw.trim().to_ascii_uppercase().as_str() {
        "US" => Market::Us,
        "HK" => Market::Hk,
        "CN" => Market::Cn,
        other => Market::Unknown(other.to_string()),
    }
}
