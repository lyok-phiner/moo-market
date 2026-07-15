//! Phase 416 Industry Detail IPC Probe.
//!
//! Usage:
//!   cargo run --example phase416_industry_detail_ipc_probe -- <socket_path> <industry_code>
//!
//! Example:
//!   cargo run --example phase416_industry_detail_ipc_probe -- /tmp/moo.sock US.BK2002

use moo::tui::ipc_us_industry::load_industry_detail;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let socket_path = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "/tmp/moo.sock".to_string());
    let industry_code = args
        .get(2)
        .cloned()
        .unwrap_or_else(|| "US.BK2002".to_string());

    match load_industry_detail(&socket_path, industry_code.clone(), false) {
        Ok(result) => {
            println!("industry_code: {}", result.industry_code);
            println!("full_name: {}", result.industry_name);
            println!("change: {:?}", result.change_pct);
            println!("constituent_count: {}", result.constituent_count);
            println!("valid_quote_count: {}", result.valid_count);
            println!(
                "invalid_quote_count: {}",
                result.constituent_count.saturating_sub(result.valid_count)
            );
            println!(
                "up: {} | down: {} | flat: {}",
                result.up_count, result.down_count, result.flat_count
            );
            if let Some(gainer) = result.top_gainers.first() {
                println!(
                    "top_gainer: {} | {} | {:.2}",
                    gainer.symbol, gainer.name, gainer.change_rate
                );
            }
            if let Some(loser) = result.top_losers.first() {
                println!(
                    "top_loser: {} | {} | {:.2}",
                    loser.symbol, loser.name, loser.change_rate
                );
            }
        }
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
    }
}
