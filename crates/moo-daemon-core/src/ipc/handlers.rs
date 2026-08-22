use crate::ipc::{
    handlers_feed_views::handle_feed_view_request,
    handlers_market_breadth::handle_get_market_breadth,
    handlers_market_data_views::{handle_get_symbol_view, handle_get_watchlist_market_data_view},
    handlers_product_pilot::handle_product_bootstrap_pilot,
    handlers_resident_manifest::handle_resident_manifest_snapshot,
    handlers_response::send_response,
    handlers_status::handle_get_status,
    handlers_subscriptions::handle_subscription_request,
    handlers_timeline::handle_timeline_request,
    handlers_us_industry::handle_get_us_industry_movers,
    handlers_warm_bootstrap::handle_warm_bootstrap_pilot,
    handlers_watchlist_dispatch::handle_watchlist_request,
};
use moo::{
    ipc::{IpcCodec, IpcMessage, IpcRequest, IpcResponse},
    MooError,
};

use crate::daemon::{DaemonService, SubscriberId, SubscriptionKey};

use std::{collections::HashSet, sync::Arc};
use tokio::sync::{mpsc, Mutex};

pub async fn handle_request(
    outbound: &mpsc::Sender<IpcMessage>,
    _codec: &dyn IpcCodec,
    service: &DaemonService,
    subscriber_id: SubscriberId,
    interests: &Arc<Mutex<HashSet<SubscriptionKey>>>,
    request: IpcRequest,
) -> Result<(), MooError> {
    // Count request messages at the daemon boundary. Relaxed atomic-like
    // accounting is intentionally kept inside the existing service lock so
    // default runtime behavior remains unchanged.
    service.record_ipc_request().await;
    // One capability cast per migrated cluster; arms reference the local
    // bindings so the dispatch stays a thin composition seam.
    let watchlist = service as &dyn crate::daemon::WatchlistCapability;
    let industry = service as &dyn crate::daemon::IndustryMarketCapability;
    let status_health = service as &dyn crate::daemon::StatusHealthCapability;
    let warm_bootstrap = service as &dyn crate::daemon::WarmBootstrapCapability;
    let market_data_views = service as &dyn moo_market_data_service::MarketDataViewsCapability;
    let subscription = service as &dyn moo_subscription_runtime::SubscriptionControlCapability;
    let timeline = service as &dyn moo_market_data_service::TimelineProviderCapability;
    let resident_manifest = service as &dyn moo_market_data_service::ResidentManifestCapability;
    match request {
        request @ (IpcRequest::GetOrderBookView { .. }
        | IpcRequest::GetTickerView { .. }
        | IpcRequest::GetCandlesView { .. }
        | IpcRequest::GetMarketDataView { .. }
        | IpcRequest::GetSnapshot { .. }) => {
            handle_feed_view_request(outbound, service, request).await
        }
        IpcRequest::GetCanonicalCompletedSeries { request_id, symbol } => {
            let series = timeline.canonical_completed_series(symbol).await;
            let response = series.map_or_else(
                || {
                    IpcMessage::Response(IpcResponse::MarketDataViewError {
                        request_id,
                        message: "CanonicalSeriesMissing".into(),
                    })
                },
                |series| {
                    IpcMessage::Response(IpcResponse::CanonicalCompletedSeries {
                        request_id,
                        series,
                    })
                },
            );
            let _ = outbound.send(response).await;
            Ok(())
        }
        request @ (IpcRequest::GetTimelineView { .. }
        | IpcRequest::GetTimelineSnapshot { .. }
        | IpcRequest::ResyncTimeline { .. }
        | IpcRequest::GetTimelineViewByKey { .. }
        | IpcRequest::GetTimelineSnapshotByKey { .. }
        | IpcRequest::ResyncTimelineByKey { .. }
        | IpcRequest::WatchTimelineByKey { .. }
        | IpcRequest::UnwatchTimelineByKey { .. }) => {
            handle_timeline_request(outbound, timeline, subscription, subscriber_id, request).await
        }
        IpcRequest::GetSymbolView { request_id, symbol } => {
            handle_get_symbol_view(outbound, market_data_views, request_id, symbol).await
        }
        IpcRequest::GetWatchlistMarketDataView {
            request_id,
            group_name,
            periods,
        } => {
            handle_get_watchlist_market_data_view(
                outbound,
                market_data_views,
                request_id,
                group_name,
                periods,
            )
            .await
        }
        request @ (IpcRequest::WatchTimeline { .. }
        | IpcRequest::UnwatchTimeline { .. }
        | IpcRequest::EnsureSymbolFeeds { .. }
        | IpcRequest::ReleaseSymbolFeeds { .. }
        | IpcRequest::Subscribe { .. }
        | IpcRequest::Unsubscribe { .. }) => {
            handle_subscription_request(outbound, subscription, subscriber_id, interests, request)
                .await
        }
        IpcRequest::GetStatus { request_id } => {
            handle_get_status(outbound, status_health, request_id).await
        }
        IpcRequest::GetDaemonHello { request_id } => {
            send_response(
                outbound,
                IpcMessage::Response(IpcResponse::DaemonHello {
                    request_id,
                    hello: service.daemon_hello().await,
                }),
            )
            .await
        }
        request @ (IpcRequest::GetWatchlist { .. }
        | IpcRequest::GetWatchlistView { .. }
        | IpcRequest::RefreshWatchlist { .. }
        | IpcRequest::AddToWatchlist { .. }
        | IpcRequest::RemoveFromWatchlist { .. }
        | IpcRequest::ListCustomGroups { .. }
        | IpcRequest::GetCustomGroupSymbols { .. }
        | IpcRequest::AddSymbolsToCustomGroup { .. }
        | IpcRequest::RemoveSymbolsFromCustomGroup { .. }
        | IpcRequest::SetCustomGroupSymbols { .. }
        | IpcRequest::MoveWatchlistItem { .. }
        | IpcRequest::GetWatchlistGroups { .. }
        | IpcRequest::GetWatchlistGroupsFromOpend { .. }
        | IpcRequest::GetWatchlistSecurities { .. }
        | IpcRequest::ModifyWatchlist { .. }
        | IpcRequest::GetConfiguredWatchlistGroup { .. }
        | IpcRequest::GetConfiguredWatchlistSecurities { .. }
        | IpcRequest::ModifyConfiguredWatchlist { .. }) => {
            handle_watchlist_request(outbound, watchlist, request).await
        }
        IpcRequest::SubscribeEvents { request_id } => {
            send_response(
                outbound,
                IpcMessage::Response(IpcResponse::EventsSubscribed { request_id }),
            )
            .await
        }
        IpcRequest::SubscribeEventsWithCapabilities {
            request_id,
            event_capabilities,
        } => {
            send_response(
                outbound,
                IpcMessage::Response(IpcResponse::EventsSubscribedWithCapabilities {
                    request_id,
                    accepted_capabilities: event_capabilities,
                }),
            )
            .await
        }
        IpcRequest::GetUsIndustryMovers { request_id } => {
            handle_get_us_industry_movers(outbound, industry, request_id).await
        }

        IpcRequest::GetMarketBreadth { request_id, market } => {
            handle_get_market_breadth(outbound, industry, request_id, market).await
        }
        IpcRequest::ProductBootstrapPilot {
            request_id,
            capabilities,
        } => handle_product_bootstrap_pilot(outbound, service, request_id, capabilities).await,
        IpcRequest::WarmBootstrapPilot {
            request_id,
            capabilities,
            known_sequence_fence,
        } => {
            handle_warm_bootstrap_pilot(
                outbound,
                warm_bootstrap,
                watchlist,
                status_health,
                request_id,
                capabilities,
                known_sequence_fence,
            )
            .await
        }
        IpcRequest::ResidentManifestSnapshot {
            request_id,
            capabilities,
            after_sequence,
        } => {
            handle_resident_manifest_snapshot(
                outbound,
                resident_manifest,
                request_id,
                capabilities,
                after_sequence,
            )
            .await
        }
        IpcRequest::RefreshStaticMetadata { request_id } => {
            handle_refresh_static_metadata(outbound, service, request_id).await
        }
    }
}

/// P192: explicit user-driven static metadata refresh.
pub(crate) async fn handle_refresh_static_metadata(
    outbound: &mpsc::Sender<IpcMessage>,
    service: &DaemonService,
    request_id: Option<u64>,
) -> Result<(), MooError> {
    tracing::info!(
        target = "static_cache",
        stage = "STATIC_REFRESH_REQUEST",
        request_id = ?request_id,
        "STATIC_REFRESH_REQUEST"
    );
    let result = service.refresh_static_metadata().await;
    use crate::daemon::static_metadata::StaticMetadataRefreshOutcome;
    let (status, retry_after_ms, error) = match &result.outcome {
        StaticMetadataRefreshOutcome::Success => {
            (moo::ipc::StaticMetadataRefreshStatus::Success, None, None)
        }
        StaticMetadataRefreshOutcome::RateLimited { retry_after_ms } => (
            moo::ipc::StaticMetadataRefreshStatus::RateLimited,
            Some(*retry_after_ms),
            None,
        ),
        StaticMetadataRefreshOutcome::Failed { kind } => (
            moo::ipc::StaticMetadataRefreshStatus::Failed,
            None,
            Some(kind.clone()),
        ),
    };
    // P194: an authoritative successful refresh clears `ReadyButRefreshRequired`;
    // push status so connected TUI clients drop the persistent stale indicator.
    if matches!(result.outcome, StaticMetadataRefreshOutcome::Success) {
        service.broadcast_status().await;
    }
    send_response(
        outbound,
        IpcMessage::Response(IpcResponse::RefreshStaticMetadataResult {
            request_id,
            revision: result.revision,
            status,
            retry_after_ms,
            refresh_required_cleared: result.refresh_required_cleared,
            error,
        }),
    )
    .await
}
