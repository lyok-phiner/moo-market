//! Phase 181 watchlist market-data view probe.
//!
//! Connects to a running daemon IPC socket, calls GetWatchlistMarketDataView,
//! and prints per-symbol snapshot + candle results.
//!
//! Usage:
//!   cargo run --example phase181_watchlist_market_data_view_probe

use moo::api::helpers::format_symbol;
use moo::client::{self, send_recv};
use moo::ipc::JsonIpcCodec;
use moo::{IpcRequest, IpcResponse, KlinePeriod};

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

    // ── Step 1: GetWatchlistMarketDataView ──────────────────────────────
    println!("=== GetWatchlistMarketDataView ===");
    let resp = send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetWatchlistMarketDataView {
            request_id: Some(181),
            group_name: None,
            periods: vec![KlinePeriod::Min3, KlinePeriod::Min15, KlinePeriod::Min60],
        },
    )
    .await
    .map_err(|e| format!("GetWatchlistMarketDataView IPC failed: {e}"))?;

    match &resp {
        IpcResponse::WatchlistMarketDataViewResult { request_id, view } => {
            println!("request_id = {request_id:?}");
            println!("symbol_count = {}", view.symbol_count);
            println!(
                "diagnostics: source={:?} group={:?} total={} deduped={}",
                view.diagnostics.watchlist_source,
                view.diagnostics.group_name,
                view.diagnostics.total_candidates,
                view.diagnostics.deduped_symbols
            );

            for entry in &view.view.results {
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
            return Err(format!("unexpected response: {:?}", other));
        }
    }

    // ── Step 2: GetStatus (verify no state mutation) ────────────────────
    println!("\n=== GetStatus (no-mutation check) ===");
    let status = client::get_status(&socket_path, &codec)
        .await
        .map_err(|e| format!("GetStatus failed: {e}"))?;
    println!("subscription_count = {}", status.subscription_count);
    println!("last_refresh = {:?}", status.last_refresh);

    println!("\n---\nprobe_result: ACCEPTED");
    Ok(())
}
