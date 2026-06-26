//! Direct OpenD history K-line probe using Qot_RequestHistoryKL.
//!
//! Tries multiple protocol IDs to find one that works on this server.
use moo::{KlinePeriod, Market, MooClient, MooConfig, Security};
use std::sync::Arc;

const SEP: &str = "---";

#[tokio::main]
async fn main() {
    let host = std::env::var("MOO_OPEND_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let port: u16 = std::env::var("MOO_OPEND_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(11111);
    let config = MooConfig {
        opend_host: host.clone(),
        opend_port: port,
        connect_timeout_ms: 10_000,
        request_timeout_ms: 30_000,
    };

    println!("phase143_direct_history_kl_probe");
    println!("host={host} port={port}");
    println!("{SEP}");

    let client = match MooClient::connect(config).await {
        Ok(c) => Arc::new(c),
        Err(e) => {
            eprintln!("connect_error: {e}");
            std::process::exit(1);
        }
    };

    if let Err(e) = client.init_connect().await {
        eprintln!("init_connect_error: {e}");
        std::process::exit(1);
    }
    println!("init_connect: ok");

    // Try protocol IDs: 3110 (official), plus likely alternatives
    let proto_ids: Vec<u32> = vec![3110, 3115, 3116, 3208, 3108];

    let symbols = [
        Security::new(Market::Us, "AAPL"),
        Security::new(Market::Us, "NVDA"),
    ];

    for pid in &proto_ids {
        std::env::set_var("MOO_OVERRIDE_KL_PROTO_ID", pid.to_string());
        // Re-create the requester isn't needed since env var is read each time
        println!("trying proto_id={pid}");
        let mut found = false;

        for sym in &symbols {
            let label = match sym.market {
                Market::Us => format!("US.{}", sym.code),
                _ => format!("{:?}.{}", sym.market, sym.code),
            };
            for (period, plabel) in &[
                (KlinePeriod::Min3, "3m"),
                (KlinePeriod::Min15, "15m"),
                (KlinePeriod::Min60, "1h"),
            ] {
                let begin = "2026-01-01 00:00:00";
                let end = "2026-12-31 23:59:59";
                let result = client
                    .request_history_kline(sym.clone(), *period, begin, end, 100)
                    .await;
                match &result {
                    Ok(r) => {
                        let count = r.candles.len();
                        if count > 0 {
                            let first = &r.candles[0].time;
                            let last = &r.candles[r.candles.len() - 1].time;
                            println!(
                                "  proto={pid} {label} {plabel}: ok bars={count} first={first} last={last}"
                            );
                            found = true;
                        } else {
                            println!("  proto={pid} {label} {plabel}: empty bars=0");
                        }
                    }
                    Err(e) => {
                        println!("  proto={pid} {label} {plabel}: FAIL {e}");
                    }
                }
            }
        }

        if found {
            println!("{SEP}");
            println!("probe_result: FOUND working protocol ID {pid}");
            return;
        }
    }

    println!("{SEP}");
    println!("probe_result: BLOCKED (no working protocol found)");
}
