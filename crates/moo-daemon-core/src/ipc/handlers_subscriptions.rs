use std::{collections::HashSet, sync::Arc};

use tokio::sync::{mpsc, Mutex};

use crate::ipc::handlers_response::send_response;
use crate::ipc::interest_helpers::{record_interests, unsubscribe_interests};
use moo::{IpcMessage, IpcRequest, IpcResponse, MooError};

use crate::daemon::{FeedLeaseOwner, SubscriberId, SubscriptionKey};
use moo_subscription_runtime::SubscriptionControlCapability;

pub(super) async fn handle_subscription_request(
    outbound: &mpsc::Sender<IpcMessage>,
    subscription_capability: &dyn SubscriptionControlCapability,
    subscriber_id: SubscriberId,
    interests: &Arc<Mutex<HashSet<SubscriptionKey>>>,
    request: IpcRequest,
) -> Result<(), MooError> {
    match request {
        IpcRequest::WatchTimeline { request_id, symbol } => {
            tracing::info!(
                target: "timeline_evidence",
                request_id = ?request_id,
                symbol = %moo::api::helpers::format_symbol(&symbol),
                request_kind = "WatchTimeline",
                "TIMELINE_DAEMON_REQUEST_RECEIVED"
            );
            let response = subscription_capability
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
            let response = subscription_capability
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
            let response = match subscription_capability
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
            let response = match subscription_capability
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
            let response = match subscription_capability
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
                subscription_capability,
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
        request => Err(MooError::Internal(format!(
            "subscription adapter received unsupported request: {request:?}"
        ))),
    }
}
