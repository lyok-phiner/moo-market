//! Direct OpenD K-line probe — bypass daemon and request K-line data directly.
use moo::{KlinePeriod, Market, MooClient, MooConfig, Security};
use std::sync::Arc;

fn opend_config() -> MooConfig {
    let host = std::env::var("MOO_OPEND_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let port = std::env::var("MOO_OPEND_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(11111);
    MooConfig {
        opend_host: host,
        opend_port: port,
        connect_timeout_ms: 10_000,
        request_timeout_ms: 30_000,
    }
}

fn format_symbol(s: &Security) -> String {
    match s.market {
        Market::Us => format!("US.{}", s.code),
        Market::Hk => format!("HK.{}", s.code),
        Market::Cn => format!("CN.{}", s.code),
        _ => format!("{:?}.{}", s.market, s.code),
    }
}

const SEP: &str = "---";

#[tokio::main]
async fn main() {
    let config = opend_config();
    println!("direct_opend_kl_probe");
    println!("host={} port={}", config.opend_host, config.opend_port);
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

    let periods: [(KlinePeriod, &str); 3] = [
        (KlinePeriod::Min3, "3m"),
        (KlinePeriod::Min15, "15m"),
        (KlinePeriod::Min60, "1h"),
    ];

    let symbols = [
        Security::new(Market::Us, "AAPL"),
        Security::new(Market::Us, "NVDA"),
    ];

    for sym in &symbols {
        let label = format_symbol(sym);
        println!("symbol: {label}");
        for (period, plabel) in &periods {
            let result = client.get_candles(sym.clone(), *period, 100).await;
            match &result {
                Ok(cr) => {
                    let count = cr.candles.len();
                    if count > 0 {
                        let first = &cr.candles[0].time;
                        let last = &cr.candles[cr.candles.len() - 1].time;
                        println!(
                            "  {:<4} ok bars={} first={} last={}",
                            plabel, count, first, last
                        );
                    } else {
                        println!("  {:<4} empty bars=0", plabel);
                    }
                }
                Err(e) => {
                    println!("  {:<4} FAIL error={}", plabel, e);
                }
            }
        }
    }

    println!("{SEP}");
    println!("probe_result: DONE");
}
