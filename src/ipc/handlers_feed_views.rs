use tokio::sync::mpsc;

use crate::{
    daemon::DaemonService,
    ipc::{handlers_response::send_response, IpcMessage, IpcRequest, IpcResponse},
    MooError,
};

pub(super) async fn handle_feed_view_request(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request: IpcRequest,
) -> Result<(), MooError> {
    match request {
        IpcRequest::GetOrderBookView { request_id, symbol } => {
            send_response(
                outbound,
                IpcMessage::Response(IpcResponse::OrderBookView {
                    request_id,
                    view: service.order_book_view(symbol).await,
                }),
            )
            .await
        }
        IpcRequest::GetTickerView {
            request_id,
            symbol,
            limit,
        } => {
            send_response(
                outbound,
                IpcMessage::Response(IpcResponse::TickerView {
                    request_id,
                    view: service.ticker_view(symbol, limit).await,
                }),
            )
            .await
        }
        IpcRequest::GetCandlesView {
            request_id,
            symbol,
            period,
            limit,
        } => {
            send_response(
                outbound,
                IpcMessage::Response(IpcResponse::CandlesView {
                    request_id,
                    view: service.candles_view(symbol, period, limit).await,
                }),
            )
            .await
        }
        IpcRequest::GetTimelineView { request_id, symbol } => {
            send_response(
                outbound,
                IpcMessage::Response(IpcResponse::TimelineView {
                    request_id,
                    view: service.timeline_view(symbol).await,
                }),
            )
            .await
        }
        IpcRequest::GetMarketDataView {
            request_id,
            symbols,
            periods,
        } => {
            let view = service.get_market_data_view(symbols, periods).await;
            send_response(
                outbound,
                IpcMessage::Response(IpcResponse::MarketDataViewResult { request_id, view }),
            )
            .await
        }
        request => Err(MooError::Internal(format!(
            "feed-view adapter received unsupported request: {request:?}"
        ))),
    }
}
