// Phase 368: Real OpenD 3433 probe
// Usage: cargo run --example phase368_probe
use moo::{MooClient, MooConfig};

fn main() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let config = MooConfig {
            opend_host: "127.0.0.1".to_string(),
            opend_port: 11111,
            ..MooConfig::default()
        };

        println!("=== Phase 368: Real OpenD Protocol 3433 Probe ===");
        println!("timestamp: {:?}", std::time::SystemTime::now());
        println!(
            "connecting to {}:{}...",
            config.opend_host, config.opend_port
        );

        let client = match MooClient::connect(config).await {
            Ok(c) => {
                println!("connected OK");
                c
            }
            Err(e) => {
                println!("connect FAILED: {e}");
                std::process::exit(1);
            }
        };

        match client.init_connect().await {
            Ok(info) => println!("init_connect OK: user_id={:?}", info.login_user_id),
            Err(e) => println!("init_connect warning: {e}"),
        }

        println!("\n=== Request: Qot_GetRiseFallDistribution (3433) ===");
        println!("market = US (11)");
        println!("security = None");

        match client.get_rise_fall_distribution().await {
            Ok(snapshot) => {
                println!("\n=== Response: SUCCESS ===");
                println!("retType: 0 (Succeed)");
                println!(
                    "plate.market: {:?}",
                    snapshot.plate.as_ref().map(|p| format!("{:?}", p.market))
                );
                println!("plate.code: {:?}", snapshot.plate.as_ref().map(|p| &p.code));
                println!("rangeList length: {}", snapshot.ranges.len());
                println!("total_count: {}", snapshot.total_count);

                let sum: u64 = snapshot.ranges.iter().map(|r| r.stock_count).sum();
                println!("sum(stockCount): {sum}");
                assert_eq!(snapshot.total_count, sum, "total_count vs sum mismatch!");

                println!("\n--- Normalized Ranges ---");
                println!(
                    "{:<4} {:<20} {:<12} {:<12} {:<10} {:<10}",
                    "Idx", "Type", "Left", "Right", "Count", "Share"
                );
                for (i, r) in snapshot.ranges.iter().enumerate() {
                    let label = format_range_label(r);
                    let pct = if snapshot.total_count > 0 {
                        format!(
                            "{:.1}%",
                            r.stock_count as f64 / snapshot.total_count as f64 * 100.0
                        )
                    } else {
                        "--".to_string()
                    };
                    println!(
                        "{:<4} {:<20} {:<12?} {:<12?} {:<10} {:<10}",
                        i, label, r.left_border, r.right_border, r.stock_count, pct
                    );
                }

                println!("\n--- 3 Refresh Cycles ---");
                for cycle in 1..=3 {
                    let start = std::time::Instant::now();
                    match client.get_rise_fall_distribution().await {
                        Ok(s) => {
                            let latency = start.elapsed();
                            println!(
                                "cycle={cycle}: success | ranges={} | total={} | latency={:?}",
                                s.ranges.len(),
                                s.total_count,
                                latency
                            );
                        }
                        Err(e) => {
                            let latency = start.elapsed();
                            println!("cycle={cycle}: FAILED | error={e} | latency={latency:?}");
                        }
                    }
                    if cycle < 3 {
                        println!("  waiting 5s...");
                        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    }
                }

                println!("\n=== Rate Limit Check ===");
                println!("requests in ~10s: 4 (1 initial + 3 cycles)");
                println!("official limit: 60/30s");
                println!("headroom: safe (4 requests < 60 limit)");
                println!("\n=== PROBE COMPLETE ===");
            }
            Err(e) => {
                println!("\n=== Response: FAILED ===");
                println!("error: {e}");
                std::process::exit(1);
            }
        }
    });
}

use moo::RiseFallRange;
fn format_range_label(range: &RiseFallRange) -> String {
    use moo::RiseFallDistributionType;
    fn bv(b: Option<i32>) -> String {
        match b {
            Some(v) => format!("{}", v as f64),
            None => "∞".into(),
        }
    }
    match range.range_type {
        RiseFallDistributionType::NegativeInfinity => format!("<{}%", bv(range.right_border)),
        RiseFallDistributionType::PositiveInfinity => format!(">{}%", bv(range.left_border)),
        RiseFallDistributionType::NormalRange => {
            format!(
                "{:.0}~{:.0}%",
                bv(range.left_border),
                bv(range.right_border)
            )
        }
        other => format!("{:?}", other),
    }
}
