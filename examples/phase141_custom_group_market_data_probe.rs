//! Custom group market data probe — enumerate symbols from custom groups and fetch
//! realtime quote + 3m/15m/1h K-line data for each symbol.
//!
//! This example exercises the daemon IPC using `moo::client` helpers.
//! It does NOT access OpenD directly.
//!
//! Usage:
//!   cargo run --example phase141_custom_group_market_data_probe
//!
//! Optional:
//!   MOO_IPC_SOCKET_PATH=/tmp/moo.sock
//!   MOO_PROBE_GROUP=RustTest           (filter to specific group)
//!   MOO_PROBE_MAX_SYMBOLS=0            (0=all, positive=limit)
//!   MOO_PROBE_KLINE_COUNT=100          (bars per K-line request)

use moo::api::helpers::format_symbol;
use moo::client;
use moo::ipc::JsonIpcCodec;
use moo::{IpcResponse, KlinePeriod};

const DEFAULT_SOCKET_PATH: &str = "/tmp/moo.sock";
const DEFAULT_KLINE_COUNT: usize = 100;

fn socket_path() -> String {
    std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_string())
}

fn probe_group() -> Option<String> {
    std::env::var("MOO_PROBE_GROUP")
        .ok()
        .filter(|s| !s.is_empty())
}

fn max_symbols() -> usize {
    std::env::var("MOO_PROBE_MAX_SYMBOLS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

fn kline_count() -> usize {
    std::env::var("MOO_PROBE_KLINE_COUNT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_KLINE_COUNT)
}

fn probe() -> Result<(), String> {
    let socket_path = socket_path();
    let codec = JsonIpcCodec;
    let kline_count = kline_count();
    let periods: [(KlinePeriod, &str); 3] = [
        (KlinePeriod::Min3, "3m"),
        (KlinePeriod::Min15, "15m"),
        (KlinePeriod::Min60, "1h"),
    ];
    let mut any_failure = false;
    let mut any_empty_kline = false;

    println!("custom_group_market_data_probe");
    println!("socket_path={socket_path}");

    // 1. GetStatus
    let status =
        client::with_ipc_runtime(|rt| rt.block_on(client::get_status(&socket_path, &codec)))?;
    println!(
        "status: subscriber_count={} subscription_count={} pending_unsubscribe={}",
        status.subscriber_count, status.subscription_count, status.pending_unsubscribe_count
    );

    // 2. ListCustomGroups
    let groups =
        client::with_ipc_runtime(|rt| rt.block_on(client::list_custom_groups(&socket_path)))?;
    println!("custom_groups: {}", groups.len());

    // 3. GetWatchlistView
    let watchlist = client::with_ipc_runtime(|rt| {
        rt.block_on(client::get_watchlist_view(&socket_path, &codec))
    })?;
    println!(
        "watchlist: groups={} total_symbols={}",
        watchlist.groups.len(),
        watchlist.total_symbols
    );

    // 4. Select target groups
    let group_filter = probe_group();
    for g in &watchlist.groups {
        if let Some(ref filter) = group_filter {
            if !g.name.contains(filter) {
                continue;
            }
        }
        println!("group: {} symbols={}", g.name, g.symbol_count);

        let max = if max_symbols() > 0 {
            max_symbols()
        } else {
            g.symbols.len()
        };
        for sv in g.symbols.iter().take(max) {
            let sec = &sv.symbol;
            let label = format_symbol(sec);
            println!("  symbol: {label}");

            // 5. EnsureSymbolFeeds
            let feeds_ok = client::with_ipc_runtime(|rt| {
                rt.block_on(client::ensure_feeds(
                    &socket_path,
                    &codec,
                    sec,
                    KlinePeriod::Min1,
                ))
            })
            .is_ok();
            if feeds_ok {
                println!("    ensure_feeds: ok");
            } else {
                any_failure = true;
                println!("    ensure_feeds: failed");
            }

            // 6. Snapshot / realtime quote
            let snap =
                client::with_ipc_runtime(|rt| rt.block_on(client::get_snapshot(&socket_path, sec)));
            match &snap {
                Ok(IpcResponse::GetSnapshotResult { results, .. }) => {
                    let cur_price = results
                        .first()
                        .and_then(|r| r.quote.as_ref())
                        .map(|q| format!("{:.2}", q.cur_price))
                        .unwrap_or_else(|| "--".into());
                    let update = results
                        .first()
                        .and_then(|r| r.quote.as_ref())
                        .and_then(|q| q.update_time.as_deref())
                        .unwrap_or("--");
                    let source = results
                        .first()
                        .map(|r| format!("{:?}", r.source))
                        .unwrap_or_else(|| "unknown".into());
                    println!("    snapshot: ok cur_price={cur_price} source={source} update_time={update}");
                }
                Ok(other) => {
                    any_failure = true;
                    println!("    snapshot: unexpected: {other:?}");
                }
                Err(e) => {
                    any_failure = true;
                    println!("    snapshot: failed error={e}");
                }
            }

            // 7. K-line for each period
            for (period, period_label) in &periods {
                let candles = client::with_ipc_runtime(|rt| {
                    rt.block_on(client::get_candles_view(
                        &socket_path,
                        sec,
                        *period,
                        kline_count,
                    ))
                });
                match &candles {
                    Ok(IpcResponse::CandlesView { view, .. }) => {
                        let count = view.items.len();
                        let first = view
                            .items
                            .first()
                            .map(|c| c.time.clone())
                            .unwrap_or_else(|| "--".into());
                        let last = view
                            .items
                            .last()
                            .map(|c| c.time.clone())
                            .unwrap_or_else(|| "--".into());
                        if count > 0 {
                            println!("    kline_{period_label}: ok bars={count} first={first} last={last}");
                        } else {
                            any_empty_kline = true;
                            println!(
                                "    kline_{period_label}: empty bars=0 reason=market_closed_or_no_data"
                            );
                        }
                    }
                    Ok(other) => {
                        any_failure = true;
                        println!("    kline_{period_label}: unexpected: {other:?}");
                    }
                    Err(e) => {
                        any_failure = true;
                        println!("    kline_{period_label}: failed error={e}");
                    }
                }
            }
        }
    }

    if any_failure {
        println!("probe_result: FAIL");
        Err("some symbol requests failed".into())
    } else if any_empty_kline {
        println!("probe_result: PARTIAL");
        // PARTIAL is non-fatal — empty data expected during off-hours
        Ok(())
    } else {
        println!("probe_result: PASS");
        Ok(())
    }
}

fn main() {
    match probe() {
        Ok(()) => {}
        Err(e) => {
            eprintln!("probe_error: {e}");
            std::process::exit(1);
        }
    }
}
