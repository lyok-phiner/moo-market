//! 000S.29 — consolidated daemon-core capability adapters.
//!
//! Every capability impl for DaemonService lives here so the service modules
//! stay under the 400-line module cap. Each adapter is a thin delegation to
//! the existing inherent service methods (the capability boundaries and
//! contract-only signatures are unchanged from 000S.20-000S.27).

use tokio::sync::mpsc;

use crate::daemon::{DaemonEvent, DaemonService, SubscriberId};
use moo::MooError;
use moo_daemon_models::IpcEvent;
use moo_domain::{BasicQuote, MarketDataFeed, Security, SubType, SymbolView};
use moo_subscription_runtime::{
    FeedLeaseOwner, SubscriptionControlCapability, SubscriptionControlError,
    SubscriptionLease as RuntimeSubscriptionLease,
};

fn sc_err(err: MooError) -> SubscriptionControlError {
    SubscriptionControlError(err.to_string())
}

impl moo_market_data_service::ResidentManifestCapability for DaemonService {
    fn resident_manifest_snapshot(
        &self,
        after_sequence: Option<u64>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = (
                        moo_domain::ResidentManifest<moo_domain::CanonicalProductPayload>,
                        u64,
                        moo_domain::ResidentReplay<moo_domain::CanonicalProductPayload>,
                    ),
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.resident_manifest_snapshot(after_sequence).await })
    }
}

impl crate::daemon::StatusHealthCapability for DaemonService {
    fn status(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = moo::DaemonStatus> + Send + '_>> {
        Box::pin(async move { self.status().await })
    }
}

impl crate::daemon::WarmBootstrapCapability for DaemonService {
    fn record_warm_bootstrap_attempt(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + '_>> {
        Box::pin(async move { self.record_warm_bootstrap_attempt().await })
    }

    fn record_warm_bootstrap_fallback(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + '_>> {
        Box::pin(async move { self.record_warm_bootstrap_fallback().await })
    }

    fn record_warm_bootstrap_success(
        &self,
        products: usize,
        bytes: usize,
        latency_us: u64,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + '_>> {
        Box::pin(async move {
            self.record_warm_bootstrap_success(products, bytes, latency_us)
                .await
        })
    }

    fn warm_cached_symbol_views<'a>(
        &'a self,
        symbols: &'a [moo_domain::Security],
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<moo_domain::SymbolView>> + Send + 'a>>
    {
        Box::pin(async move { self.warm_cached_symbol_views(symbols).await })
    }

    fn warm_cached_timeline_view(
        &self,
        security: moo_domain::Security,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Option<moo_domain::TimelineView>> + Send + '_>,
    > {
        Box::pin(async move { self.warm_cached_timeline_view(security).await })
    }

    fn warm_cached_candles_view(
        &self,
        security: moo_domain::Security,
        period: moo::KlinePeriod,
        limit: usize,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Option<moo_domain::CandlesView>> + Send + '_>,
    > {
        Box::pin(async move { self.warm_cached_candles_view(security, period, limit).await })
    }
}

impl SubscriptionControlCapability for DaemonService {
    fn subscribe(
        &self,
        interests: Vec<(Security, SubType)>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<RuntimeSubscriptionLease, SubscriptionControlError>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            let daemon_lease = DaemonService::subscribe(self, interests)
                .await
                .map_err(sc_err)?;
            let (tx, rx) = mpsc::channel(256);
            let mut daemon_rx = daemon_lease.receiver;
            tokio::spawn(async move {
                while let Some(event) = daemon_rx.recv().await {
                    if let DaemonEvent::BasicQuote(quote) = event {
                        let _ = tx.send(quote).await;
                    }
                }
            });
            Ok(RuntimeSubscriptionLease {
                subscriber_id: daemon_lease.subscriber_id,
                receiver: rx,
                initial_snapshot: daemon_lease.initial_snapshot,
            })
        })
    }

    fn subscribe_events(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = tokio::sync::broadcast::Receiver<IpcEvent>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { DaemonService::subscribe_events(self).await })
    }

    fn remove_subscriber(
        &self,
        subscriber_id: SubscriberId,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<(), SubscriptionControlError>> + Send + '_>,
    > {
        Box::pin(async move {
            DaemonService::remove_subscriber(self, subscriber_id)
                .await
                .map_err(sc_err)
        })
    }

    fn ensure_symbol_feeds_for(
        &self,
        owner: FeedLeaseOwner,
        symbol: Security,
        feeds: Vec<MarketDataFeed>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<SymbolView, SubscriptionControlError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            DaemonService::ensure_symbol_feeds_for(self, owner, symbol, feeds)
                .await
                .map_err(sc_err)
        })
    }

    fn release_symbol_feeds_for(
        &self,
        owner: FeedLeaseOwner,
        symbol: Security,
        feeds: Vec<MarketDataFeed>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<SymbolView, SubscriptionControlError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            DaemonService::release_symbol_feeds_for(self, owner, symbol, feeds)
                .await
                .map_err(sc_err)
        })
    }

    fn add_interests_for_subscriber(
        &self,
        subscriber_id: SubscriberId,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<Vec<BasicQuote>, SubscriptionControlError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            DaemonService::add_interests_for_subscriber(self, subscriber_id, securities, sub_types)
                .await
                .map_err(sc_err)
        })
    }

    fn unsubscribe(
        &self,
        subscriber_id: SubscriberId,
        security: Security,
        sub_type: SubType,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<(), SubscriptionControlError>> + Send + '_>,
    > {
        Box::pin(async move {
            DaemonService::unsubscribe(self, subscriber_id, &security, sub_type)
                .await
                .map_err(sc_err)
        })
    }
}

impl crate::daemon::WatchlistCapability for DaemonService {
    fn watchlist_snapshot(
        &self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = moo_domain::WatchlistSnapshot> + Send + '_>,
    > {
        Box::pin(async move { self.watchlist_snapshot().await })
    }

    fn watchlist_view(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = moo_domain::WatchlistView> + Send + '_>>
    {
        Box::pin(async move { self.watchlist_view().await })
    }

    fn configured_watchlist_group(
        &self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Option<moo::WatchlistGroupName>> + Send + '_>,
    > {
        Box::pin(async move { self.configured_watchlist_group().await })
    }

    fn opend_connection_generation(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = u64> + Send + '_>> {
        Box::pin(async move { self.opend_status().await.generation })
    }

    fn get_watchlist_securities_from_opend(
        &self,
        group_name: moo::WatchlistGroupName,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<moo::GetWatchlistSecuritiesResult, moo::MooError>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.get_watchlist_securities_from_opend(group_name).await })
    }

    fn watchlist_membership_publication(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = moo_domain::WatchlistMembershipPublication>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.watchlist_membership_publication().await })
    }

    fn commit_configured_watchlist_membership(
        &self,
        expected_version: u64,
        group: moo::WatchlistGroupName,
        ordered_members: Vec<moo::Security>,
        connection_generation: u64,
        source: moo_domain::WatchlistPublicationSource,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<moo_domain::WatchlistMembershipPublication, moo::MooError>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.commit_configured_watchlist_membership(
                expected_version,
                group,
                ordered_members,
                connection_generation,
                source,
            )
            .await
        })
    }

    fn modify_watchlist_foundation(
        &self,
        request: moo::ModifyWatchlistRequest,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::ModifyWatchlistResult, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.modify_watchlist_foundation(request).await })
    }

    fn fetch_watchlist_groups_from_opend(
        &self,
        filter: moo::WatchlistGroupFilter,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::GetWatchlistGroupsResult, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.fetch_watchlist_groups_from_opend(filter).await })
    }

    fn get_exact_custom_watchlist_securities(
        &self,
        group_name: moo::WatchlistGroupName,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<moo::GetWatchlistSecuritiesResult, moo::MooError>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.get_exact_custom_watchlist_securities(group_name).await })
    }

    fn get_remote_custom_watchlist_groups(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo_domain::WatchlistGroupsView, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.get_remote_custom_watchlist_groups().await })
    }

    fn refresh_watchlist_runtime(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::RefreshWatchlistResult, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.refresh_watchlist_runtime().await })
    }

    fn list_configured_custom_groups(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<Vec<moo::WatchlistGroup>, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.list_configured_custom_groups().await })
    }

    fn get_configured_custom_group_symbols<'a>(
        &'a self,
        group_name: &'a str,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<Vec<moo::WatchlistItem>, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.get_configured_custom_group_symbols(group_name).await })
    }

    fn add_symbols_to_configured_custom_group<'a>(
        &'a self,
        group_name: &'a str,
        symbols: Vec<moo::Security>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::CustomGroupMutationResult, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.add_symbols_to_configured_custom_group(group_name, symbols)
                .await
        })
    }

    fn remove_symbols_from_configured_custom_group<'a>(
        &'a self,
        group_name: &'a str,
        symbols: Vec<moo::Security>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::CustomGroupMutationResult, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.remove_symbols_from_configured_custom_group(group_name, symbols)
                .await
        })
    }

    fn reorder_configured_custom_group<'a>(
        &'a self,
        group_name: &'a str,
        security: moo::Security,
        direction: moo::WatchlistMoveDirection,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::WatchlistReorderResult, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.reorder_configured_custom_group(group_name, security, direction)
                .await
        })
    }

    fn set_configured_custom_group_symbols<'a>(
        &'a self,
        group_name: &'a str,
        symbols: Vec<moo::Security>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo::CustomGroupSetResult, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.set_configured_custom_group_symbols(group_name, symbols)
                .await
        })
    }

    fn modify_configured_watchlist<'a>(
        &'a self,
        group_name: &'a str,
        op: moo::WatchlistModifyOp,
        securities: Vec<moo::Security>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Result<moo_domain::WatchlistSnapshot, moo::MooError>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            self.modify_configured_watchlist(group_name, op, securities)
                .await
        })
    }
}

impl moo_market_data_service::MarketDataViewsCapability for DaemonService {
    fn symbol_view(
        &self,
        security: moo_domain::Security,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = moo_domain::SymbolView> + Send + '_>>
    {
        Box::pin(async move { self.symbol_view(security).await })
    }

    fn get_watchlist_market_data_view(
        &self,
        group_name: Option<String>,
        periods: Vec<moo::KlinePeriod>,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = moo_domain::WatchlistMarketDataView> + Send + '_>,
    > {
        Box::pin(async move {
            self.get_watchlist_market_data_view(group_name, periods)
                .await
        })
    }
}

impl moo_market_data_service::TimelineProviderCapability for DaemonService {
    fn timeline_view(
        &self,
        security: moo_domain::Security,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = moo_domain::TimelineView> + Send + '_>>
    {
        Box::pin(async move { self.timeline_view(security).await })
    }

    fn timeline_snapshot_by_key<'a>(
        &'a self,
        key: &'a moo_domain::TimelineDatasetKey,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Option<moo_domain::TimelineSnapshot>> + Send + 'a>,
    > {
        Box::pin(async move { self.timeline_snapshot_by_key(key).await })
    }

    fn canonical_completed_series(
        &self,
        symbol: moo_domain::Security,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<Output = Option<moo_domain::CanonicalCompletedSeries>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.canonical_completed_series(symbol).await })
    }
}

impl crate::daemon::IndustryMarketCapability for DaemonService {
    fn us_industry_movers(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<moo_domain::UsIndustryDirectionalRankings, moo::MooError>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.us_industry_movers().await })
    }

    fn get_rise_fall_distribution(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<moo_domain::MarketBreadthSnapshot, moo::MooError>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.get_rise_fall_distribution().await })
    }
}
