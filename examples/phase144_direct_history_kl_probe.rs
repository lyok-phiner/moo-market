//! Direct OpenD history K-line probe using Qot_RequestHistoryKL at protocol ID 3103.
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

    println!("phase144_direct_history_kl_probe");
    println!("host={host} port={port}");
    println!("protocol=Qot_RequestHistoryKL proto_id=3103");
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
    println!("{SEP}");

    let symbols = [
        Security::new(Market::Us, "AAPL"),
        Security::new(Market::Us, "NVDA"),
    ];

    struct Pt {
        period: KlinePeriod,
        label: &'static str,
    }
    let periods = [
        Pt {
            period: KlinePeriod::Min3,
            label: "3m",
        },
        Pt {
            period: KlinePeriod::Min15,
            label: "15m",
        },
        Pt {
            period: KlinePeriod::Min60,
            label: "1h",
        },
    ];

    // Use a date range that should contain trading data: last 30 days
    let begin = "2026-05-01 00:00:00";
    let end = "2026-12-31 23:59:59";
    let max_count = 200;

    for sym in &symbols {
        let label = match sym.market {
            Market::Us => format!("US.{}", sym.code),
            _ => format!("{:?}.{}", sym.market, sym.code),
        };
        println!("symbol: {label} (begin={begin} end={end} max={max_count})");
        for pt in &periods {
            let result = client
                .request_history_kline(sym.clone(), pt.period, begin, end, max_count)
                .await;
            match &result {
                Ok(r) => {
                    let count = r.candles.len();
                    if count > 0 {
                        let first = &r.candles[0].time;
                        let last = &r.candles[r.candles.len() - 1].time;
                        println!(
                            "  {:<4} ok bars={} first={} last={}",
                            pt.label, count, first, last
                        );
                    } else {
                        println!("  {:<4} empty bars=0", pt.label);
                    }
                }
                Err(e) => {
                    println!("  {:<4} FAIL error={}", pt.label, e);
                }
            }
        }
    }

    println!("{SEP}");
    println!("probe_result: DONE");
}
