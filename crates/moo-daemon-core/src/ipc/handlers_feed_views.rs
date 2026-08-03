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
        IpcRequest::GetTimelineView { request_id, symbol }
        | IpcRequest::GetTimelineSnapshot { request_id, symbol }
        | IpcRequest::ResyncTimeline {
            request_id, symbol, ..
        } => {
            let legacy = service.timeline_view(symbol).await;
            let snapshot = moo::TimelineSnapshot {
                symbol: legacy.symbol.clone(),
                session: legacy.session.clone(),
                points: legacy.items,
                status: match legacy.status {
                    moo::FeedDataStatus::Live => moo::TimelineStatus::Ready,
                    moo::FeedDataStatus::SubscribedNoData => moo::TimelineStatus::Loading,
                    moo::FeedDataStatus::Stale => moo::TimelineStatus::Stale,
                    moo::FeedDataStatus::Failed => moo::TimelineStatus::Error,
                    moo::FeedDataStatus::NotRequested | moo::FeedDataStatus::Subscribing => {
                        moo::TimelineStatus::Loading
                    }
                },
                generation: 0,
                revision: 0,
                requested_trading_date: legacy
                    .session
                    .as_ref()
                    .map(|session| session.market_date.clone()),
                source: Some(moo::TimelineDatasetSource::MemoryCache),
                acquisition_state: Some(moo::TimelineAcquisitionState::Ready),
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
                    snapshot: snapshot.unwrap_or_else(|| moo::TimelineSnapshot {
                        symbol: key.symbol.clone(),
                        session: None,
                        points: Vec::new(),
                        status: moo::TimelineStatus::Unavailable,
                        generation: 0,
                        revision: 0,
                        requested_trading_date: Some(key.requested_trading_date.clone()),
                        source: None,
                        acquisition_state: Some(moo::TimelineAcquisitionState::Unavailable),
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
