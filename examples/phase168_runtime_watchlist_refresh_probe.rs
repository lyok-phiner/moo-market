//! Runtime watchlist refresh probe for Phase 168.
//!
//! Connects to a running daemon IPC socket, calls RefreshWatchlist,
//! prints the structured result, and verifies GetCandlesView still works.
//!
//! Usage:
//!   cargo run --example phase168_runtime_watchlist_refresh_probe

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

    // ── Step 1: RefreshWatchlist ──────────────────────────────────────
    println!("=== RefreshWatchlist ===");
    let refresh_resp = send_recv(
        &socket_path,
        &codec,
        IpcRequest::RefreshWatchlist {
            request_id: Some(42),
        },
    )
    .await
    .map_err(|e| format!("RefreshWatchlist IPC failed: {e}"))?;

    match &refresh_resp {
        IpcResponse::RefreshWatchlistAck {
            request_id,
            snapshot,
            result,
        } => {
            println!("request_id = {request_id:?}");
            println!("snapshot items = {}", snapshot.items.len());
            println!("refresh result:");
            println!("  total_candidates   = {}", result.gating.total_candidates);
            println!(
                "  watchlist_candidates = {}",
                result.gating.watchlist_candidates
            );
            println!(
                "  restored_candidates  = {}",
                result.gating.restored_candidates
            );
            println!("  open    = {}", result.gating.open);
            println!("  closed  = {}", result.gating.closed);
            println!("  unknown = {}", result.gating.unknown);
            println!("  fallback = {}", result.gating.fallback);
            println!("  subscribed = {}", result.gating.subscribed);
            println!("  skipped    = {}", result.gating.skipped);
            if !result.gating.decisions.is_empty() {
                println!("  decisions:");
                for d in &result.gating.decisions {
                    let sym = format_symbol(&d.security);
                    println!(
                        "    {sym}: state={:?} source={:?} action={:?} raw_state={:?}",
                        d.state, d.source, d.action, d.raw_state
                    );
                }
            }
        }
        other => {
            return Err(format!("unexpected refresh response: {:?}", other));
        }
    }

    // ── Step 2: GetStatus (verify last_refresh) ─────────────────────────
    println!("\n=== GetStatus.last_refresh ===");
    let status = client::get_status(&socket_path, &codec)
        .await
        .map_err(|e| format!("GetStatus failed: {e}"))?;

    match &status.last_refresh {
        moo::daemon::service::RefreshStatus::NotRun => {
            println!("last_refresh = NotRun");
        }
        moo::daemon::service::RefreshStatus::Success(r) => {
            println!("last_refresh = Success");
            println!("  total   = {}", r.gating.total_candidates);
            println!("  open    = {}", r.gating.open);
            println!("  closed  = {}", r.gating.closed);
            println!("  subscribed = {}", r.gating.subscribed);
            println!("  skipped    = {}", r.gating.skipped);
            println!("  diff added   = {}", r.diff.added.len());
            println!("  diff removed = {}", r.diff.removed.len());
            println!("  diff unchanged = {}", r.diff.unchanged.len());
        }
        moo::daemon::service::RefreshStatus::Failed(f) => {
            println!("last_refresh = Failed: {}", f.message);
        }
    }

    // ── Step 3: GetCandlesView ─────────────────────────────────────────
    let symbols = [
        Security::new(Market::Us, "AAPL"),
        Security::new(Market::Us, "NVDA"),
    ];
    let periods = [
        (KlinePeriod::Min3, "3m"),
        (KlinePeriod::Min15, "15m"),
        (KlinePeriod::Min60, "1h"),
    ];

    println!("\n=== GetCandlesView ===");
    let mut all_ok = true;
    for sym in &symbols {
        println!("symbol: {}", format_symbol(sym));
        for (period, label) in &periods {
            let result = client::get_candles_view(&socket_path, sym, *period, 100).await;
            match &result {
                Ok(IpcResponse::CandlesView { view, .. }) => {
                    let count = view.items.len();
                    if count > 0 {
                        let first = &view.items[0].time;
                        let last = &view.items[count - 1].time;
                        println!(
                            "  {:<4} ok bars={} first={} last={}",
                            label, count, first, last
                        );
                    } else {
                        println!("  {:<4} ok bars=0 (valid empty)", label);
                    }
                }
                Ok(other) => {
                    println!("  {:<4} ERR unexpected={:?}", label, other);
                    all_ok = false;
                }
                Err(e) => {
                    println!("  {:<4} FAIL error={}", label, e);
                    all_ok = false;
                }
            }
        }
    }

    if all_ok {
        println!("\n---\nprobe_result: ACCEPTED");
    } else {
        println!("\n---\nprobe_result: DEGRADED");
    }

    Ok(())
}
