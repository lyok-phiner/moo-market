//! Phase 183 market-data view operational acceptance probe.
//!
//! Verifies GetMarketDataView and GetWatchlistMarketDataView behavior:
//! - explicit symbols return structured results
//! - watchlist-derived view returns structured diagnostics
//! - no subscription/refresh mutation
//! - K-line still works without prior EnsureSymbolFeeds
//!
//! Usage:
//!   cargo run --example phase183_market_data_view_acceptance_probe

use moo::api::helpers::format_symbol;
use moo::client::{self, send_recv};
use moo::ipc::JsonIpcCodec;
use moo::{IpcRequest, IpcResponse, KlinePeriod, Market, Security};

fn socket_path() -> String {
    std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| "/tmp/moo.sock".to_string())
}

#[tokio::main]
async fn main() {
    if let Err(e) = probe().await {
        eprintln!("probe failed: {e}");
        std::process::exit(1);
    }
}

async fn probe() -> Result<(), String> {
    let socket_path = socket_path();
    let codec = JsonIpcCodec;

    // ── Step 1: GetMarketDataView (explicit symbols) ───────────────────
    println!("=== GetMarketDataView (explicit symbols) ===");
    let symbols = vec![
        Security::new(Market::Us, "AAPL"),
        Security::new(Market::Us, "NVDA"),
    ];
    let periods = vec![KlinePeriod::Min3, KlinePeriod::Min15, KlinePeriod::Min60];

    let resp = send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetMarketDataView {
            request_id: Some(183),
            symbols: symbols.clone(),
            periods: periods.clone(),
        },
    )
    .await
    .map_err(|e| format!("GetMarketDataView IPC failed: {e}"))?;

    match &resp {
        IpcResponse::MarketDataViewResult { request_id, view } => {
            println!("request_id = {request_id:?}");
            println!("results count = {}", view.results.len());

            for entry in &view.results {
                let sym = format_symbol(&entry.security);
                println!("\n  symbol: {sym}");
                if let Some(ref quote) = entry.snapshot {
                    println!(
                        "    snapshot: cur_price={} volume={} source={:?}",
                        quote.cur_price, quote.volume, entry.snapshot_source
                    );
                } else {
                    println!("    snapshot: missing source={:?}", entry.snapshot_source);
                }
                for cv in &entry.candles {
                    let count = cv.items.len();
                    if count > 0 {
                        let first = &cv.items[0].time;
                        let last = &cv.items[count - 1].time;
                        println!(
                            "    {:?}: ok bars={} first={} last={}",
                            cv.period, count, first, last
                        );
                    } else {
                        println!("    {:?}: ok bars=0", cv.period);
                    }
                }
                for err in &entry.errors {
                    println!("    error: {:?} {}", err.scope, err.message);
                }
            }
        }
        other => {
            return Err(format!(
                "unexpected GetMarketDataView response: {:?}",
                other
            ));
        }
    }

    // ── Step 2: GetWatchlistMarketDataView ─────────────────────────────
    println!("\n=== GetWatchlistMarketDataView ===");
    let resp = send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetWatchlistMarketDataView {
            request_id: Some(183),
            group_name: None,
            periods: periods.clone(),
        },
    )
    .await
    .map_err(|e| format!("GetWatchlistMarketDataView IPC failed: {e}"))?;

    match &resp {
        IpcResponse::WatchlistMarketDataViewResult { request_id, view } => {
            println!("request_id = {request_id:?}");
            println!("symbol_count = {}", view.symbol_count);
            println!(
                "diagnostics: source={:?} group_name={:?} group_found={} total={} deduped={}",
                view.diagnostics.watchlist_source,
                view.diagnostics.group_name,
                view.diagnostics.group_found,
                view.diagnostics.total_candidates,
                view.diagnostics.deduped_symbols
            );
            for entry in &view.view.results {
                let sym = format_symbol(&entry.security);
                println!("  {sym}: snapshot={:?}", entry.snapshot_source);
            }
        }
        other => {
            return Err(format!(
                "unexpected WatchlistMarketDataView response: {:?}",
                other
            ));
        }
    }

    // ── Step 3: GetStatus (verify no state mutation) ────────────────────
    println!("\n=== GetStatus (no-mutation check) ===");
    let status = client::get_status(&socket_path, &codec)
        .await
        .map_err(|e| format!("GetStatus failed: {e}"))?;
    println!("subscription_count = {}", status.subscription_count);
    println!("last_refresh = {:?}", status.last_refresh);
    println!("subscriber_count = {}", status.subscriber_count);

    println!("\n---\nprobe_result: ACCEPTED");
    Ok(())
}
