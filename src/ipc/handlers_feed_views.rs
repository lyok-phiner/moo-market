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
        IpcRequest::GetTimelineView { request_id, symbol }
        | IpcRequest::GetTimelineSnapshot { request_id, symbol }
        | IpcRequest::ResyncTimeline {
            request_id, symbol, ..
        } => {
            let legacy = service.timeline_view(symbol).await;
            let snapshot = crate::TimelineSnapshot {
                symbol: legacy.symbol.clone(),
                session: legacy.session.clone(),
                points: legacy.items,
                status: match legacy.status {
                    crate::FeedDataStatus::Live => crate::TimelineStatus::Ready,
                    crate::FeedDataStatus::SubscribedNoData => crate::TimelineStatus::Loading,
                    crate::FeedDataStatus::Stale => crate::TimelineStatus::Stale,
                    crate::FeedDataStatus::Failed => crate::TimelineStatus::Error,
                    crate::FeedDataStatus::NotRequested | crate::FeedDataStatus::Subscribing => {
                        crate::TimelineStatus::Loading
                    }
                },
                generation: 0,
                revision: 0,
                requested_trading_date: legacy
                    .session
                    .as_ref()
                    .map(|session| session.market_date.clone()),
                source: Some(crate::TimelineDatasetSource::MemoryCache),
                acquisition_state: Some(crate::TimelineAcquisitionState::Ready),
            };
            send_response(
                outbound,
                IpcMessage::Response(IpcResponse::TimelineSnapshot {
                    request_id,
                    snapshot,
                }),
            )
            .await
        }
        IpcRequest::GetTimelineViewByKey { request_id, key }
        | IpcRequest::GetTimelineSnapshotByKey { request_id, key }
        | IpcRequest::ResyncTimelineByKey {
            request_id, key, ..
        } => {
            let snapshot = service.timeline_snapshot_by_key(&key).await;
            send_response(
                outbound,
                IpcMessage::Response(IpcResponse::TimelineSnapshot {
                    request_id,
                    snapshot: snapshot.unwrap_or_else(|| crate::TimelineSnapshot {
                        symbol: key.symbol.clone(),
                        session: None,
                        points: Vec::new(),
                        status: crate::TimelineStatus::Unavailable,
                        generation: 0,
                        revision: 0,
                        requested_trading_date: Some(key.requested_trading_date.clone()),
                        source: None,
                        acquisition_state: Some(crate::TimelineAcquisitionState::Unavailable),
                    }),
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
