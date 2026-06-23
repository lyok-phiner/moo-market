// Phase 025: GUI Shell Bootstrap
//
// This is the GUI-facing entry point for the moo application.
// It communicates only with the daemon through IPC.
// It does NOT access OpenD directly.
//
// Required IPC calls:
//   - GetStatus
//   - GetWatchlistView
//   - GetSymbolView (for selected/default symbol)

use moo::{
    ipc::{
        read_framed_message, write_framed_message, IpcCodec, JsonIpcCodec, DEFAULT_MAX_FRAME_LEN,
    },
    IpcMessage, IpcRequest, IpcResponse, Market, Security,
};
use tokio::net::UnixStream;

#[tokio::main]
async fn main() {
    if let Err(err) = run().await {
        eprintln!("moo-gui bootstrap failed: {err}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let socket_path =
        std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| "/tmp/moo.sock".into());
    let codec = JsonIpcCodec;

    println!("moo-gui bootstrap");
    println!("socket_path={socket_path}");

    // 1. GetStatus — confirm daemon is alive and responsive
    let status = send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetStatus {
            request_id: Some(1),
        },
    )
    .await?;
    match &status {
        IpcResponse::Status { status, .. } => {
            println!(
                "status: subscriber_count={} subscription_count={} pending_unsubscribe={}",
                status.subscriber_count,
                status.subscription_count,
                status.pending_unsubscribe_count
            );
        }
        other => return Err(format!("unexpected status response: {other:?}").into()),
    }

    // 2. GetWatchlistView — retrieve current daemon watchlist projection
    let watchlist = send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetWatchlistView {
            request_id: Some(2),
        },
    )
    .await?;
    let watchlist_view = match &watchlist {
        IpcResponse::WatchlistView { view, .. } => {
            println!("watchlist_source={:?}", view.source);
            println!("watchlist_groups={}", view.groups.len());
            view
        }
        other => return Err(format!("unexpected watchlist response: {other:?}").into()),
    };

    // 3. Select a symbol using the Phase 025 rule:
    //    first symbol from the first non-empty group, or fallback to US.AAPL
    let selected_symbol = select_symbol(watchlist_view);
    println!("selected_symbol={}", format_symbol(&selected_symbol));

    // 4. GetSymbolView — retrieve current daemon symbol projection
    let symbol_resp = send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetSymbolView {
            request_id: Some(3),
            symbol: selected_symbol,
        },
    )
    .await?;
    match symbol_resp {
        IpcResponse::SymbolView { view, .. } => {
            println!("symbol_quote_status={:?}", view.feed_status.basic_quote);
            match &view.quote {
                Some(quote) => {
                    println!("symbol_last_price={:?}", quote.last_price);
                    println!("symbol_volume={:?}", quote.volume);
                }
                None => {
                    println!("symbol_quote=None");
                }
            }
        }
        IpcResponse::SymbolViewError { message, .. } => {
            println!("symbol_view_error={message}");
        }
        other => return Err(format!("unexpected symbol view response: {other:?}").into()),
    }

    println!("PASS");
    Ok(())
}

fn format_symbol(symbol: &Security) -> String {
    let market_str = match &symbol.market {
        Market::Us => "US",
        Market::Hk => "HK",
        Market::Cn => "CN",
        Market::Unknown(s) => s.as_str(),
    };
    format!("{market_str}.{}", symbol.code)
}

/// Select the first symbol from the first non-empty watchlist group.
///
/// Selection rule for Phase 025:
/// - If `GetWatchlistView` returns at least one symbol, select the first symbol
///   from the first non-empty group.
/// - If the watchlist is empty, fall back to `US.AAPL` for `GetSymbolView`
///   boundary validation.
fn select_symbol(watchlist_view: &moo::WatchlistView) -> Security {
    for group in &watchlist_view.groups {
        if !group.symbols.is_empty() {
            return group.symbols[0].symbol.clone();
        }
    }
    Security {
        market: Market::Us,
        code: "AAPL".to_string(),
    }
}

async fn send_recv(
    socket_path: &str,
    codec: &JsonIpcCodec,
    request: IpcRequest,
) -> Result<IpcResponse, Box<dyn std::error::Error>> {
    let mut stream = UnixStream::connect(socket_path).await.map_err(|err| {
        format!(
            "cannot connect to daemon at {socket_path}: {err}. \
             Is the daemon running? Start it with `cargo run --bin moo-daemon` or \
             set MOO_IPC_SOCKET_PATH to point to a running daemon."
        )
    })?;
    let bytes = codec.encode(&IpcMessage::Request(request))?;
    write_framed_message(&mut stream, &bytes).await?;
    let bytes = read_framed_message(&mut stream, DEFAULT_MAX_FRAME_LEN).await?;
    match codec.decode(&bytes)? {
        IpcMessage::Response(response) => Ok(response),
        IpcMessage::Request(request) => Err(format!("unexpected request: {request:?}").into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo::{
        FeedDataStatus, SymbolDisplay, WatchlistGroupType, WatchlistGroupView, WatchlistLoadStatus,
        WatchlistSource, WatchlistSymbolView,
    };

    fn us_aapl() -> Security {
        Security {
            market: Market::Us,
            code: "AAPL".to_string(),
        }
    }

    fn us_nvda() -> Security {
        Security {
            market: Market::Us,
            code: "NVDA".to_string(),
        }
    }

    fn make_watchlist_view(groups: Vec<WatchlistGroupView>) -> moo::WatchlistView {
        let count: usize = groups.iter().map(|g| g.symbols.len()).sum();
        moo::WatchlistView {
            source: WatchlistSource::CustomGroupsOnly,
            load_status: WatchlistLoadStatus::Complete,
            groups,
            total_symbols: count,
            subscribed_count: 0,
            warnings: vec![],
        }
    }

    fn symbol_view(sym: Security) -> WatchlistSymbolView {
        let label = match &sym.market {
            Market::Us => format!("US.{}", sym.code),
            Market::Hk => format!("HK.{}", sym.code),
            Market::Cn => format!("CN.{}", sym.code),
            Market::Unknown(s) => format!("{}.{}", s, sym.code),
        };
        WatchlistSymbolView {
            display: SymbolDisplay {
                market: format!("{:?}", sym.market),
                code: sym.code.clone(),
                name: None,
                label,
            },
            subscribed: false,
            quote_status: FeedDataStatus::NotRequested,
            freshness: None,
            symbol: sym,
        }
    }

    #[test]
    fn select_symbol_returns_first_from_first_non_empty_group() {
        let view = make_watchlist_view(vec![
            WatchlistGroupView {
                name: "EmptyGroup".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
            WatchlistGroupView {
                name: "TechGroup".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![symbol_view(us_aapl()), symbol_view(us_nvda())],
                symbol_count: 2,
            },
        ]);
        assert_eq!(select_symbol(&view), us_aapl());
    }

    #[test]
    fn select_symbol_skips_empty_groups() {
        let view = make_watchlist_view(vec![
            WatchlistGroupView {
                name: "Empty".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
            WatchlistGroupView {
                name: "Stocks".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![symbol_view(us_nvda())],
                symbol_count: 1,
            },
        ]);
        assert_eq!(select_symbol(&view), us_nvda());
    }

    #[test]
    fn select_symbol_falls_back_when_watchlist_empty() {
        let view = make_watchlist_view(vec![]);
        assert_eq!(select_symbol(&view), us_aapl());
    }

    #[test]
    fn select_symbol_falls_back_when_all_groups_empty() {
        let view = make_watchlist_view(vec![
            WatchlistGroupView {
                name: "Empty1".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
            WatchlistGroupView {
                name: "Empty2".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
        ]);
        assert_eq!(select_symbol(&view), us_aapl());
    }
}
