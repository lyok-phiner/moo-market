//! Daemon operational acceptance probe.
//!
//! Connects to a running daemon IPC socket and verifies:
//! - `GetStatus` succeeds and exposes diagnostics + startup feed status.
//! - `GetCandlesView` returns bars for US.AAPL and US.NVDA at 3m/15m/1h.
//!
//! Usage:
//!   cargo run --example phase163_operational_acceptance_probe
//!
//! For diagnostic force-fail verification, see:
//!   docs/daemon_operational_acceptance.md

use moo::api::helpers::format_symbol;
use moo::client;
use moo::{IpcResponse, KlinePeriod, Market, Security};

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

    // ── Step 1: GetStatus ──────────────────────────────────────────────
    println!("=== GetStatus ===");
    match client::get_status(&socket_path, &moo::ipc::JsonIpcCodec).await {
        Ok(status) => {
            println!(
                "diagnostics.startup_feed_force_fail = {:?}",
                status.diagnostics.startup_feed_force_fail
            );

            match &status.startup_feed {
                moo::daemon::service::StartupFeedStatus::NotRun => {
                    println!("startup_feed = NotRun");
                }
                moo::daemon::service::StartupFeedStatus::Success(result) => {
                    println!("startup_feed = Success");
                    println!("  total_candidates     = {}", result.total_candidates);
                    println!("  watchlist_candidates = {}", result.watchlist_candidates);
                    println!("  restored_candidates  = {}", result.restored_candidates);
                    println!("  open    = {}", result.open);
                    println!("  closed  = {}", result.closed);
                    println!("  unknown = {}", result.unknown);
                    println!("  fallback = {}", result.fallback);
                    println!("  subscribed = {}", result.subscribed);
                    println!("  skipped    = {}", result.skipped);
                    if !result.decisions.is_empty() {
                        println!("  decisions:");
                        for d in &result.decisions {
                            let sym = format_symbol(&d.security);
                            println!(
                                "    {sym}: state={:?} source={:?} action={:?} raw_state={:?}",
                                d.state, d.source, d.action, d.raw_state
                            );
                        }
                    }
                }
                moo::daemon::service::StartupFeedStatus::Failed(failure) => {
                    println!("startup_feed = Failed");
                    println!("  kind                    = {:?}", failure.kind);
                    println!("  message                 = {}", failure.message);
                    println!(
                        "  previous_result_present = {}",
                        failure.previous_result_present
                    );
                    println!("  failed_at_unix_ms      = {:?}", failure.failed_at_unix_ms);
                }
            }
        }
        Err(e) => {
            println!("  GetStatus FAILED: {e}");
        }
    }

    // ── Step 2: GetCandlesView ─────────────────────────────────────────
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
        println!("\n---\nprobe_result: DEGRADED (some requests failed)");
    }

    Ok(())
}
