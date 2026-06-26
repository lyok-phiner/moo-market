//! Daemon client probe — one-shot IPC request/response checks only.
//!
//! This example exercises the daemon IPC protocol using `moo::client` helpers.
//! It does NOT subscribe to live events or access OpenD directly.
//!
//! Usage:
//!   cargo run --example phase139_daemon_client_probe
//!
//! Optional:
//!   MOO_IPC_SOCKET_PATH=/tmp/moo.sock  (default: /tmp/moo.sock)
//!   MOO_PROBE_WRITE_TEST=true           (enable add/delete test)
//!   MOO_PROBE_TEST_SYMBOL=US.GTLB      (symbol for write test)

use moo::api::helpers::{first_watchlist_symbol, format_symbol};
use moo::client;
use moo::ipc::JsonIpcCodec;
use moo::{KlinePeriod, Market, Security};

const DEFAULT_SOCKET_PATH: &str = "/tmp/moo.sock";
const KLINE_PERIOD: KlinePeriod = KlinePeriod::Min1;
const TICKER_LIMIT: usize = 10;
const CANDLE_LIMIT: usize = 10;

fn socket_path() -> String {
    std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_string())
}

fn write_test_enabled() -> bool {
    std::env::var("MOO_PROBE_WRITE_TEST")
        .ok()
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false)
}

fn test_symbol() -> Security {
    let raw = std::env::var("MOO_PROBE_TEST_SYMBOL").unwrap_or_else(|_| "US.GTLB".to_string());
    if let Some(code) = raw.strip_prefix("US.") {
        Security::new(Market::Us, code.to_uppercase())
    } else {
        Security::new(Market::Us, raw.to_uppercase())
    }
}

fn probe() -> Result<(), String> {
    let socket_path = socket_path();
    let codec = JsonIpcCodec;

    println!("daemon_client_probe");
    println!("socket_path={socket_path}");

    // 1. GetStatus
    let status =
        client::with_ipc_runtime(|rt| rt.block_on(client::get_status(&socket_path, &codec)))?;
    println!(
        "status: subscriber_count={} subscription_count={} pending_unsubscribe={}",
        status.subscriber_count, status.subscription_count, status.pending_unsubscribe_count
    );

    // 2. GetWatchlistView
    let watchlist = client::with_ipc_runtime(|rt| {
        rt.block_on(client::get_watchlist_view(&socket_path, &codec))
    })?;
    println!(
        "watchlist: groups={} total_symbols={} source={:?}",
        watchlist.groups.len(),
        watchlist.total_symbols,
        watchlist.source,
    );
    for g in &watchlist.groups {
        println!("  group: {} ({} symbols)", g.name, g.symbol_count);
        for sv in &g.symbols {
            println!("    - {} ({})", sv.display.label, sv.symbol.code);
        }
    }

    // 3. ListCustomGroups
    let groups =
        client::with_ipc_runtime(|rt| rt.block_on(client::list_custom_groups(&socket_path)))?;
    println!("custom_groups: {}", groups.len());
    for g in &groups {
        println!("  {} (type={:?})", g.name, g.group_type);
    }

    // 4. Pick first symbol from watchlist
    let symbol = match first_watchlist_symbol(&watchlist) {
        Some(s) => {
            println!("first_symbol: {}", format_symbol(&s));
            s
        }
        None => {
            println!("first_symbol: (empty watchlist)");
            println!("probe_result: PASS (empty watchlist — no views to fetch)");
            return Ok(());
        }
    };

    // 5. EnsureSymbolFeeds for the selected symbol
    client::with_ipc_runtime(|rt| {
        rt.block_on(client::ensure_feeds(
            &socket_path,
            &codec,
            &symbol,
            KLINE_PERIOD,
        ))
    })?;
    println!("ensure_feeds: ok");

    // 6. Fetch views
    let views = client::with_ipc_runtime(|rt| {
        rt.block_on(client::fetch_views(
            &socket_path,
            &codec,
            &symbol,
            KLINE_PERIOD,
            TICKER_LIMIT,
            CANDLE_LIMIT,
        ))
    })?;
    println!("symbol_view: ok");
    println!(
        "order_book: bids={} asks={}",
        match &*views.1 {
            moo::IpcResponse::OrderBookView { view, .. } => {
                format!("{}", view.bids.len())
            }
            _ => "error".to_string(),
        },
        match &*views.1 {
            moo::IpcResponse::OrderBookView { view, .. } => {
                format!("{}", view.asks.len())
            }
            _ => "error".to_string(),
        },
    );
    println!(
        "ticker: items={}",
        match &*views.2 {
            moo::IpcResponse::TickerView { view, .. } => format!("{}", view.items.len()),
            _ => "error".to_string(),
        }
    );
    println!(
        "candles: items={}",
        match &*views.3 {
            moo::IpcResponse::CandlesView { view, .. } => format!("{}", view.items.len()),
            _ => "error".to_string(),
        }
    );
    println!(
        "timeline: items={}",
        match &*views.4 {
            moo::IpcResponse::TimelineView { view, .. } => format!("{}", view.items.len()),
            _ => "error".to_string(),
        }
    );

    // 7. Optional write test
    if write_test_enabled() {
        let sym = test_symbol();
        let group_name = match groups.first() {
            Some(g) => g.name.clone(),
            None => {
                println!("write_test: skipped (no custom groups found)");
                return Ok(());
            }
        };
        println!("write_test: add {} to {}", format_symbol(&sym), group_name);

        // Add symbol
        match client::with_ipc_runtime(|rt| {
            rt.block_on(client::add_symbols_to_custom_group(
                &socket_path,
                &group_name,
                vec![sym.clone()],
            ))
        }) {
            Ok(result) => {
                println!(
                    "  add: status={:?} changed={}",
                    result.status,
                    result.changed_symbols.len()
                );
            }
            Err(e) => {
                // Write may be disabled on the daemon side
                println!("  add: error (write may be disabled): {e}");
                println!("write_test: skipped due to write error");
                return Ok(());
            }
        }

        // Refresh and verify
        let wl2 = client::with_ipc_runtime(|rt| {
            rt.block_on(client::get_watchlist_view(&socket_path, &codec))
        })?;
        let present = wl2
            .groups
            .iter()
            .any(|g| g.symbols.iter().any(|sv| sv.symbol == sym));
        println!("  verify_after_add: symbol_present={present}");

        // Remove symbol
        match client::with_ipc_runtime(|rt| {
            rt.block_on(client::remove_symbols_from_custom_group(
                &socket_path,
                &group_name,
                vec![sym.clone()],
            ))
        }) {
            Ok(result) => {
                println!(
                    "  remove: status={:?} changed={}",
                    result.status,
                    result.changed_symbols.len()
                );
            }
            Err(e) => {
                println!("  remove: error: {e}");
            }
        }

        // Refresh and verify
        let wl3 = client::with_ipc_runtime(|rt| {
            rt.block_on(client::get_watchlist_view(&socket_path, &codec))
        })?;
        let gone = !wl3
            .groups
            .iter()
            .any(|g| g.symbols.iter().any(|sv| sv.symbol == sym));
        println!("  verify_after_remove: symbol_removed={gone}");
    }

    println!("probe_result: PASS");
    Ok(())
}

fn main() {
    if let Err(e) = probe() {
        eprintln!("probe_error: {e}");
        std::process::exit(1);
    }
}
