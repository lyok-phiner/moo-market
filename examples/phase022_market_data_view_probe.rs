use moo::{
    ipc::{read_framed_message, write_framed_message, IpcCodec, DEFAULT_MAX_FRAME_LEN},
    IpcMessage, IpcRequest, IpcResponse, JsonIpcCodec, Market, MarketDataFeed, Security,
};
use tokio::net::UnixStream;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let socket_path =
        std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| "/tmp/moo.sock".into());
    let symbol = Security {
        market: Market::Us,
        code: std::env::var("MOO_PHASE022_SYMBOL").unwrap_or_else(|_| "AAPL".into()),
    };
    let codec = JsonIpcCodec;

    println!("=== Phase 022 Market Data View Probe ===");
    println!("socket_path={socket_path}");
    println!("symbol={symbol:?}");

    let watchlist = send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetWatchlistView {
            request_id: Some(1),
        },
    )
    .await?;
    match watchlist {
        IpcResponse::WatchlistView { view, .. } => {
            println!("watchlist_source={:?}", view.source);
            println!("watchlist_load_status={:?}", view.load_status);
            println!("watchlist_groups={}", view.groups.len());
            println!("watchlist_total_symbols={}", view.total_symbols);
            println!("watchlist_subscribed_count={}", view.subscribed_count);
        }
        other => return Err(format!("unexpected watchlist response: {other:?}").into()),
    }

    let symbol_view = send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetSymbolView {
            request_id: Some(2),
            symbol: symbol.clone(),
        },
    )
    .await?;
    match symbol_view {
        IpcResponse::SymbolView { view, .. } => {
            println!("symbol_label={}", view.display.label);
            println!("basic_quote_status={:?}", view.feed_status.basic_quote);
            println!("quote_present={}", view.quote.is_some());
        }
        other => return Err(format!("unexpected symbol response: {other:?}").into()),
    }

    let ensure = send_recv(
        &socket_path,
        &codec,
        IpcRequest::EnsureSymbolFeeds {
            request_id: Some(3),
            symbol: symbol.clone(),
            feeds: vec![
                MarketDataFeed::BasicQuote,
                MarketDataFeed::Kline {
                    period: moo::KlinePeriod::Min1,
                },
            ],
        },
    )
    .await?;
    match ensure {
        IpcResponse::SymbolFeedsAck { view, .. } => {
            println!(
                "ensure_basic_quote_status={:?}",
                view.feed_status.basic_quote
            );
            println!("ensure_kline_statuses={:?}", view.feed_status.kline);
        }
        other => return Err(format!("unexpected ensure response: {other:?}").into()),
    }

    let release = send_recv(
        &socket_path,
        &codec,
        IpcRequest::ReleaseSymbolFeeds {
            request_id: Some(4),
            symbol,
            feeds: vec![MarketDataFeed::BasicQuote],
        },
    )
    .await?;
    match release {
        IpcResponse::SymbolFeedsAck { view, .. } => {
            println!(
                "release_basic_quote_status={:?}",
                view.feed_status.basic_quote
            );
        }
        other => return Err(format!("unexpected release response: {other:?}").into()),
    }

    println!("PASS");
    Ok(())
}

async fn send_recv(
    socket_path: &str,
    codec: &JsonIpcCodec,
    request: IpcRequest,
) -> Result<IpcResponse, Box<dyn std::error::Error>> {
    let mut stream = UnixStream::connect(socket_path).await?;
    let bytes = codec.encode(&IpcMessage::Request(request))?;
    write_framed_message(&mut stream, &bytes).await?;
    let bytes = read_framed_message(&mut stream, DEFAULT_MAX_FRAME_LEN).await?;
    match codec.decode(&bytes)? {
        IpcMessage::Response(response) => Ok(response),
        IpcMessage::Request(request) => Err(format!("unexpected request: {request:?}").into()),
        IpcMessage::Event(_) => Err("unexpected event message; only Requests are expected".into()),
    }
}
