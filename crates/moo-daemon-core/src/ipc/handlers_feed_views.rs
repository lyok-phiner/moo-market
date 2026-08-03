use tokio::sync::mpsc;

use crate::ipc::handlers_response::send_response;
use moo::{
    ipc::{IpcMessage, IpcRequest, IpcResponse},
    MooError,
};

use crate::daemon::DaemonService;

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
        IpcRequest::GetSnapshot {
            request_id,
            securities,
            sub_types: _,
        } => {
            tracing::info!(
                ?request_id,
                securities = securities.len(),
                "IPC GetSnapshot request"
            );
            let response = match service.get_snapshot(securities).await {
                Ok(results) => IpcResponse::GetSnapshotResult {
                    request_id,
                    results,
                },
                Err(err) => IpcResponse::GetSnapshotError {
                    request_id,
                    message: err.to_string(),
                },
            };
            send_response(outbound, IpcMessage::Response(response)).await
        }
        request => Err(MooError::Internal(format!(
            "feed-view adapter received unsupported request: {request:?}"
        ))),
    }
}
