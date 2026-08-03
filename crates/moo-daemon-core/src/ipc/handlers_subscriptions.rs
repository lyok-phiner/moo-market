use std::{collections::HashSet, sync::Arc};

use tokio::sync::{mpsc, Mutex};

use crate::ipc::handlers_response::send_response;
use crate::ipc::interest_helpers::{record_interests, unsubscribe_interests};
use moo::{IpcMessage, IpcRequest, IpcResponse, MooError};

use crate::daemon::{DaemonService, FeedLeaseOwner, SubscriberId, SubscriptionKey};

pub(super) async fn handle_subscription_request(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    subscriber_id: SubscriberId,
    interests: &Arc<Mutex<HashSet<SubscriptionKey>>>,
    request: IpcRequest,
) -> Result<(), MooError> {
    match request {
        IpcRequest::WatchTimeline { request_id, symbol } => {
            let response = service
                .ensure_symbol_feeds_for(
                    FeedLeaseOwner::session(subscriber_id),
                    symbol.clone(),
                    vec![moo::MarketDataFeed::Timeline],
                )
                .await;
            match response {
                Ok(_) => {
                    send_response(
                        outbound,
                        IpcMessage::Response(IpcResponse::TimelineStatus {
                            request_id,
                            status: moo::TimelineStatusUpdate {
                                symbol,
                                status: moo::TimelineStatus::Loading,
                                generation: 0,
                                revision: None,
                            },
                        }),
                    )
                    .await
                }
                Err(error) => {
                    send_response(
                        outbound,
                        IpcMessage::Response(IpcResponse::ConnectionError {
                            message: error.to_string(),
                        }),
                    )
                    .await
                }
            }
        }
        IpcRequest::UnwatchTimeline { request_id, symbol } => {
            let response = service
                .release_symbol_feeds_for(
                    FeedLeaseOwner::session(subscriber_id),
                    symbol.clone(),
                    vec![moo::MarketDataFeed::Timeline],
                )
                .await;
            match response {
                Ok(_) => {
                    send_response(
                        outbound,
                        IpcMessage::Response(IpcResponse::TimelineStatus {
                            request_id,
                            status: moo::TimelineStatusUpdate {
                                symbol,
                                status: moo::TimelineStatus::Unavailable,
                                generation: 0,
                                revision: None,
                            },
                        }),
                    )
                    .await
                }
                Err(error) => {
                    send_response(
                        outbound,
                        IpcMessage::Response(IpcResponse::ConnectionError {
                            message: error.to_string(),
                        }),
                    )
                    .await
                }
            }
        }
        IpcRequest::WatchTimelineByKey { request_id, key } => {
            if service.timeline_snapshot_by_key(&key).await.is_none() {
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
            let response = service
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
            if service.timeline_snapshot_by_key(&key).await.is_none() {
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
            let response = service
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
        IpcRequest::EnsureSymbolFeeds {
            request_id,
            symbol,
            feeds,
        } => {
            tracing::info!(
                ?request_id,
                symbol = %moo::api::helpers::format_symbol(&symbol),
                feeds = ?feeds,
                "TIMELINE_LIFECYCLE stage=TIMELINE_REQUEST_RECEIVED_BY_DAEMON"
            );
            let response = match service
                .ensure_symbol_feeds_for(
                    FeedLeaseOwner::session(subscriber_id),
                    symbol.clone(),
                    feeds.clone(),
                )
                .await
            {
                Ok(view) => IpcResponse::SymbolFeedsAck {
                    request_id,
                    symbol,
                    feeds,
                    view,
                },
                Err(err) => IpcResponse::SymbolViewError {
                    request_id,
                    message: err.to_string(),
                },
            };
            send_response(outbound, IpcMessage::Response(response)).await
        }
        IpcRequest::ReleaseSymbolFeeds {
            request_id,
            symbol,
            feeds,
        } => {
            tracing::info!(
                ?request_id,
                symbol = ?symbol,
                feeds = feeds.len(),
                "IPC ReleaseSymbolFeeds request"
            );
            let response = match service
                .release_symbol_feeds_for(
                    FeedLeaseOwner::session(subscriber_id),
                    symbol.clone(),
                    feeds.clone(),
                )
                .await
            {
                Ok(view) => IpcResponse::SymbolFeedsAck {
                    request_id,
                    symbol,
                    feeds,
                    view,
                },
                Err(err) => IpcResponse::SymbolViewError {
                    request_id,
                    message: err.to_string(),
                },
            };
            send_response(outbound, IpcMessage::Response(response)).await
        }
        IpcRequest::Subscribe {
            request_id,
            securities,
            sub_types,
        } => {
            tracing::info!(
                ?request_id,
                securities = securities.len(),
                sub_types = sub_types.len(),
                "IPC Subscribe request"
            );
            let response = match service
                .add_interests_for_subscriber(subscriber_id, securities.clone(), sub_types.clone())
                .await
            {
                Ok(_snapshots) => {
                    record_interests(interests, &securities, &sub_types).await;
                    IpcResponse::SubscribeAck {
                        request_id,
                        securities,
                        sub_types,
                    }
                }
                Err(err) => IpcResponse::SubscribeError {
                    request_id,
                    message: err.to_string(),
                },
            };
            send_response(outbound, IpcMessage::Response(response)).await
        }
        IpcRequest::Unsubscribe {
            request_id,
            securities,
            sub_types,
        } => {
            tracing::info!(
                ?request_id,
                securities = securities.len(),
                sub_types = sub_types.len(),
                "IPC Unsubscribe request"
            );
            let response = match unsubscribe_interests(
                service,
                subscriber_id,
                interests,
                &securities,
                &sub_types,
            )
            .await
            {
                Ok(()) => IpcResponse::UnsubscribeAck {
                    request_id,
                    securities,
                    sub_types,
                },
                Err(err) => IpcResponse::UnsubscribeError {
                    request_id,
                    message: err.to_string(),
                },
            };
            send_response(outbound, IpcMessage::Response(response)).await
        }
        IpcRequest::GetSnapshot {
            request_id,
            securities,
            sub_types,
        } => {
            tracing::info!(
                ?request_id,
                securities = securities.len(),
                sub_types = sub_types.len(),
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
            "subscription adapter received unsupported request: {request:?}"
        ))),
    }
}
