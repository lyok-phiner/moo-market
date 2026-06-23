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
        code: std::env::var("MOO_PHASE023_SYMBOL").unwrap_or_else(|_| "AAPL".into()),
    };
    let codec = JsonIpcCodec;

    println!("=== Phase 023 OrderBook/Ticker View Probe ===");
    println!("socket_path={socket_path}");
    println!("symbol={symbol:?}");

    let initial_order_book = send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetOrderBookView {
            request_id: Some(1),
            symbol: symbol.clone(),
        },
    )
    .await?;
    match initial_order_book {
        IpcResponse::OrderBookView { view, .. } => {
            println!("initial_order_book_status={:?}", view.status);
            println!("initial_order_book_bids={}", view.bids.len());
            println!("initial_order_book_asks={}", view.asks.len());
        }
        other => return Err(format!("unexpected order book response: {other:?}").into()),
    }

    let initial_ticker = send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetTickerView {
            request_id: Some(2),
            symbol: symbol.clone(),
            limit: 999,
        },
    )
    .await?;
    match initial_ticker {
        IpcResponse::TickerView { view, .. } => {
            println!("initial_ticker_status={:?}", view.status);
            println!("initial_ticker_items={}", view.items.len());
        }
        other => return Err(format!("unexpected ticker response: {other:?}").into()),
    }

    let ensure = send_recv(
        &socket_path,
        &codec,
        IpcRequest::EnsureSymbolFeeds {
            request_id: Some(3),
            symbol: symbol.clone(),
            feeds: vec![MarketDataFeed::OrderBook, MarketDataFeed::Ticker],
        },
    )
    .await?;
    match ensure {
        IpcResponse::SymbolFeedsAck { view, .. } => {
            println!("ensure_order_book_status={:?}", view.feed_status.order_book);
            println!("ensure_ticker_status={:?}", view.feed_status.ticker);
        }
        other => return Err(format!("unexpected ensure response: {other:?}").into()),
    }

    let requested_order_book = send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetOrderBookView {
            request_id: Some(4),
            symbol: symbol.clone(),
        },
    )
    .await?;
    match requested_order_book {
        IpcResponse::OrderBookView { view, .. } => {
            println!("requested_order_book_status={:?}", view.status);
            println!("requested_order_book_bids={}", view.bids.len());
            println!("requested_order_book_asks={}", view.asks.len());
        }
        other => return Err(format!("unexpected requested order book response: {other:?}").into()),
    }

    let requested_ticker = send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetTickerView {
            request_id: Some(5),
            symbol: symbol.clone(),
            limit: 999,
        },
    )
    .await?;
    match requested_ticker {
        IpcResponse::TickerView { view, .. } => {
            println!("requested_ticker_status={:?}", view.status);
            println!("requested_ticker_items={}", view.items.len());
        }
        other => return Err(format!("unexpected requested ticker response: {other:?}").into()),
    }

    let release = send_recv(
        &socket_path,
        &codec,
        IpcRequest::ReleaseSymbolFeeds {
            request_id: Some(6),
            symbol,
            feeds: vec![MarketDataFeed::OrderBook, MarketDataFeed::Ticker],
        },
    )
    .await?;
    match release {
        IpcResponse::SymbolFeedsAck { view, .. } => {
            println!(
                "release_order_book_status={:?}",
                view.feed_status.order_book
            );
            println!("release_ticker_status={:?}", view.feed_status.ticker);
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
