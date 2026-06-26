//! Daemon IPC candles probe — test multiple K-line periods via the daemon IPC path.
use moo::api::helpers::format_symbol;
use moo::client;
use moo::ipc::JsonIpcCodec;
use moo::{IpcResponse, KlinePeriod, Market, Security};

const DEFAULT_SOCKET_PATH: &str = "/tmp/moo.sock";
const KLINE_COUNT: usize = 100;
const SEP: &str = "---";

fn socket_path() -> String {
    std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_string())
}

fn probe() -> Result<(), String> {
    let socket_path = socket_path();
    let codec = JsonIpcCodec;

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

    let symbols = [
        Security::new(Market::Us, "AAPL"),
        Security::new(Market::Us, "NVDA"),
    ];

    println!("daemon_candles_probe");
    println!("socket_path={socket_path}");
    println!("{SEP}");

    for sym in &symbols {
        let label = format_symbol(sym);
        println!("symbol: {label}");
        for pt in &periods {
            let feeds_ok = client::with_ipc_runtime(|rt| {
                rt.block_on(client::ensure_feeds(&socket_path, &codec, sym, pt.period))
            })
            .is_ok();
            if !feeds_ok {
                println!("  {:<4} FAIL ensure_feeds_failed", pt.label);
                continue;
            }
            let result = client::with_ipc_runtime(|rt| {
                rt.block_on(client::get_candles_view(
                    &socket_path,
                    sym,
                    pt.period,
                    KLINE_COUNT,
                ))
            });
            match &result {
                Ok(IpcResponse::CandlesView { view, .. }) => {
                    let count = view.items.len();
                    if count > 0 {
                        let first = &view.items[0].time;
                        let last = &view.items[view.items.len() - 1].time;
                        println!(
                            "  {:<4} ok bars={} first={} last={}",
                            pt.label, count, first, last
                        );
                    } else {
                        println!("  {:<4} empty bars=0", pt.label);
                    }
                }
                Ok(other) => {
                    println!("  {:<4} ERR unexpected={:?}", pt.label, other);
                }
                Err(e) => {
                    println!("  {:<4} FAIL error={}", pt.label, e);
                }
            }
        }
    }

    println!("{SEP}");
    println!("probe_result: DONE");
    Ok(())
}

fn main() {
    if let Err(e) = probe() {
        eprintln!("probe_error: {e}");
        std::process::exit(1);
    }
}
