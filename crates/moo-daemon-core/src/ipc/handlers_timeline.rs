use tokio::sync::mpsc;

use crate::ipc::handlers_response::send_response;
use moo::{ipc::IpcRequest, IpcMessage, IpcResponse, MooError};
use moo_market_data_service::TimelineProviderCapability;
use moo_subscription_runtime::SubscriptionControlCapability;

use crate::daemon::{FeedLeaseOwner, SubscriberId};

pub(super) async fn handle_timeline_request(
    outbound: &mpsc::Sender<IpcMessage>,
    timeline: &dyn TimelineProviderCapability,
    subscription: &dyn SubscriptionControlCapability,
    subscriber_id: SubscriberId,
    request: IpcRequest,
) -> Result<(), MooError> {
    match request {
        IpcRequest::GetTimelineView { request_id, symbol }
        | IpcRequest::GetTimelineSnapshot { request_id, symbol }
        | IpcRequest::ResyncTimeline {
            request_id, symbol, ..
        } => {
            let legacy = timeline.timeline_view(symbol).await;
            let snapshot = moo::TimelineSnapshot {
                symbol: legacy.symbol.clone(),
                forming_bar: None,
                completed_bars: Vec::new(),
                canonical: None,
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
                completed_revision: 0,
                live_revision: 0,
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
            let snapshot = timeline.timeline_snapshot_by_key(&key).await;
            send_response(
                outbound,
                IpcMessage::Response(IpcResponse::TimelineSnapshot {
                    request_id,
                    snapshot: snapshot.unwrap_or_else(|| moo::TimelineSnapshot {
                        symbol: key.symbol.clone(),
                        forming_bar: None,
                        completed_bars: Vec::new(),
                        canonical: None,
                        session: None,
                        points: Vec::new(),
                        status: moo::TimelineStatus::Unavailable,
                        generation: 0,
                        revision: 0,
                        completed_revision: 0,
                        live_revision: 0,
                        requested_trading_date: Some(key.requested_trading_date.clone()),
                        source: None,
                        acquisition_state: Some(moo::TimelineAcquisitionState::Unavailable),
                    }),
                }),
            )
            .await
        }
        IpcRequest::WatchTimelineByKey { request_id, key } => {
            if timeline.timeline_snapshot_by_key(&key).await.is_none() {
                return send_response(
                    outbound,
                    IpcMessage::Response(IpcResponse::TimelineStatus {
                        request_id,
                        status: moo::TimelineStatusUpdate {
                            symbol: key.symbol,
                            status: moo::TimelineStatus::Unavailable,
                            generation: 0,
                            revision: None,
                        },
                    }),
                )
                .await;
            }
            let response = subscription
                .ensure_symbol_feeds_for(
                    FeedLeaseOwner::session(subscriber_id),
                    key.symbol.clone(),
                    vec![moo::MarketDataFeed::Timeline],
                )
                .await;
            let status = if response.is_ok() {
                moo::TimelineStatus::Loading
            } else {
                moo::TimelineStatus::Error
            };
            send_response(
                outbound,
                IpcMessage::Response(IpcResponse::TimelineStatus {
                    request_id,
                    status: moo::TimelineStatusUpdate {
                        symbol: key.symbol,
                        status,
                        generation: 0,
                        revision: None,
                    },
                }),
            )
            .await
        }
        IpcRequest::UnwatchTimelineByKey { request_id, key } => {
            if timeline.timeline_snapshot_by_key(&key).await.is_none() {
                return send_response(
                    outbound,
                    IpcMessage::Response(IpcResponse::TimelineStatus {
                        request_id,
                        status: moo::TimelineStatusUpdate {
                            symbol: key.symbol,
                            status: moo::TimelineStatus::Unavailable,
                            generation: 0,
                            revision: None,
                        },
                    }),
                )
                .await;
            }
            let response = subscription
                .release_symbol_feeds_for(
                    FeedLeaseOwner::session(subscriber_id),
                    key.symbol.clone(),
                    vec![moo::MarketDataFeed::Timeline],
                )
                .await;
            let status = if response.is_ok() {
                moo::TimelineStatus::Unavailable
            } else {
                moo::TimelineStatus::Error
            };
            send_response(
                outbound,
                IpcMessage::Response(IpcResponse::TimelineStatus {
                    request_id,
                    status: moo::TimelineStatusUpdate {
                        symbol: key.symbol,
                        status,
                        generation: 0,
                        revision: None,
                    },
                }),
            )
            .await
        }
        request => Err(MooError::Internal(format!(
            "timeline adapter received unsupported request: {request:?}"
        ))),
    }
}
