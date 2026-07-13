// Phase 368: Verify market breadth IPC via daemon
use moo::tui::ipc::TuiIpcClient;
use std::time::Instant;

fn main() {
    let client = TuiIpcClient::new("/tmp/moo.sock");
    println!("=== Phase 368: Market Breadth IPC Verification ===");
    println!("socket: {}", client.socket_path());

    // 3 refresh cycles
    for cycle in 1..=3 {
        let start = Instant::now();
        match client.load_market_breadth() {
            Ok(snapshot) => {
                let elapsed = start.elapsed();
                println!(
                    "cycle={}: OK | ranges={} | total={} | latency={:?} | plate={:?}",
                    cycle,
                    snapshot.ranges.len(),
                    snapshot.total_count,
                    elapsed,
                    snapshot.plate.as_ref().map(|p| &p.code),
                );
                for (i, r) in snapshot.ranges.iter().enumerate() {
                    let pct = if snapshot.total_count > 0 {
                        format!(
                            "{:.1}%",
                            r.stock_count as f64 / snapshot.total_count as f64 * 100.0
                        )
                    } else {
                        "--".into()
                    };
                    println!(
                        "  [{i}] type={:?} left={:?} right={:?} count={} share={pct}",
                        r.range_type, r.left_border, r.right_border, r.stock_count
                    );
                }

                // Verify counts match
                let sum: u64 = snapshot.ranges.iter().map(|r| r.stock_count).sum();
                if sum == snapshot.total_count {
                    println!("  total={} == sum={} ✓", snapshot.total_count, sum);
                } else {
                    println!("  MISMATCH: total={} != sum={sum}", snapshot.total_count);
                }
            }
            Err(e) => {
                println!("cycle={}: FAILED | error={}", cycle, e);
            }
        }
        if cycle < 3 {
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    }
    println!("\n=== IPC VERIFICATION COMPLETE ===");
}
