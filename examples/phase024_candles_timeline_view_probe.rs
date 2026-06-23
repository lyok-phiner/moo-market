use moo::{
    ipc::{read_framed_message, write_framed_message, IpcCodec, DEFAULT_MAX_FRAME_LEN},
    IpcMessage, IpcRequest, IpcResponse, JsonIpcCodec, KlinePeriod, Market, MarketDataFeed,
    Security,
};
use tokio::net::UnixStream;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let socket_path =
        std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| "/tmp/moo.sock".into());
    let symbol = Security {
        market: Market::Us,
        code: std::env::var("MOO_PHASE024_SYMBOL").unwrap_or_else(|_| "AAPL".into()),
    };
    let period = KlinePeriod::Min1;
    let codec = JsonIpcCodec;

    println!("=== Phase 024 Candles/Timeline View Probe ===");
    println!("socket_path={socket_path}");
    println!("symbol={symbol:?}");
    println!("period={period:?}");

    match send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetCandlesView {
            request_id: Some(1),
            symbol: symbol.clone(),
            period,
            limit: 2_000,
        },
    )
    .await?
    {
        IpcResponse::CandlesView { view, .. } => {
            println!("initial_candles_status={:?}", view.status);
            println!("initial_candles_items={}", view.items.len());
            println!("initial_candles_period={:?}", view.period);
        }
        other => return Err(format!("unexpected candles response: {other:?}").into()),
    }

    match send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetTimelineView {
            request_id: Some(2),
            symbol: symbol.clone(),
        },
    )
    .await?
    {
        IpcResponse::TimelineView { view, .. } => {
            println!("initial_timeline_status={:?}", view.status);
            println!("initial_timeline_items={}", view.items.len());
        }
        other => return Err(format!("unexpected timeline response: {other:?}").into()),
    }

    match send_recv(
        &socket_path,
        &codec,
        IpcRequest::EnsureSymbolFeeds {
            request_id: Some(3),
            symbol: symbol.clone(),
            feeds: vec![MarketDataFeed::Kline { period }, MarketDataFeed::Timeline],
        },
    )
    .await?
    {
        IpcResponse::SymbolFeedsAck { view, .. } => {
            let kline_status = view
                .feed_status
                .kline
                .iter()
                .find(|status| status.period == period)
                .map(|status| status.status)
                .ok_or("missing kline status")?;
            println!("ensure_candles_status={kline_status:?}");
            println!("ensure_timeline_status={:?}", view.feed_status.timeline);
        }
        other => return Err(format!("unexpected ensure response: {other:?}").into()),
    }

    match send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetCandlesView {
            request_id: Some(4),
            symbol: symbol.clone(),
            period,
            limit: 2_000,
        },
    )
    .await?
    {
        IpcResponse::CandlesView { view, .. } => {
            println!("requested_candles_status={:?}", view.status);
            println!("requested_candles_items={}", view.items.len());
        }
        other => return Err(format!("unexpected requested candles response: {other:?}").into()),
    }

    match send_recv(
        &socket_path,
        &codec,
        IpcRequest::GetTimelineView {
            request_id: Some(5),
            symbol: symbol.clone(),
        },
    )
    .await?
    {
        IpcResponse::TimelineView { view, .. } => {
            println!("requested_timeline_status={:?}", view.status);
            println!("requested_timeline_items={}", view.items.len());
        }
        other => return Err(format!("unexpected requested timeline response: {other:?}").into()),
    }

    match send_recv(
        &socket_path,
        &codec,
        IpcRequest::ReleaseSymbolFeeds {
            request_id: Some(6),
            symbol,
            feeds: vec![MarketDataFeed::Kline { period }, MarketDataFeed::Timeline],
        },
    )
    .await?
    {
        IpcResponse::SymbolFeedsAck { view, .. } => {
            let kline_status = view
                .feed_status
                .kline
                .iter()
                .find(|status| status.period == period)
                .map(|status| status.status)
                .ok_or("missing kline status")?;
            println!("release_candles_status={kline_status:?}");
            println!("release_timeline_status={:?}", view.feed_status.timeline);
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
