//! 000S.22 — SubscriptionControlCapability: the subscription/interest compile
//! cluster's contract, owned by moo-subscription-runtime.
//!
//! Signatures use only registered contracts (moo-domain / moo-daemon-models /
//! runtime-local types). No daemon-core implementation type appears here.

use std::pin::Pin;

use moo_daemon_models::IpcEvent;
use moo_domain::{BasicQuote, MarketDataFeed, Security, SubType, SymbolView};
use tokio::sync::broadcast;

use crate::{FeedLeaseOwner, SubscriberId};

/// Error surfaced by subscription/interest operations. Display preserves the
/// underlying daemon error message so IPC responses are byte-identical.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionControlError(pub String);

impl std::fmt::Display for SubscriptionControlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SubscriptionControlError {}

/// Client lease for a daemon session: identity + the per-subscriber quote
/// stream (BasicQuote) + the initial snapshot returned at subscribe time.
pub struct SubscriptionLease {
    pub subscriber_id: SubscriberId,
    pub receiver: tokio::sync::mpsc::Receiver<BasicQuote>,
    pub initial_snapshot: Option<BasicQuote>,
}

/// Narrow capability for the Subscription/Interest IPC cluster.
pub trait SubscriptionControlCapability: Send + Sync {
    fn subscribe(
        &self,
        interests: Vec<(Security, SubType)>,
    ) -> Pin<
        Box<
            dyn std::future::Future<Output = Result<SubscriptionLease, SubscriptionControlError>>
                + Send
                + '_,
        >,
    >;

    fn subscribe_events(
        &self,
    ) -> Pin<Box<dyn std::future::Future<Output = broadcast::Receiver<IpcEvent>> + Send + '_>>;

    fn remove_subscriber(
        &self,
        subscriber_id: SubscriberId,
    ) -> Pin<Box<dyn std::future::Future<Output = Result<(), SubscriptionControlError>> + Send + '_>>;

    fn ensure_symbol_feeds_for(
        &self,
        owner: FeedLeaseOwner,
        symbol: Security,
        feeds: Vec<MarketDataFeed>,
    ) -> Pin<
        Box<
            dyn std::future::Future<Output = Result<SymbolView, SubscriptionControlError>>
                + Send
                + '_,
        >,
    >;

    fn release_symbol_feeds_for(
        &self,
        owner: FeedLeaseOwner,
        symbol: Security,
        feeds: Vec<MarketDataFeed>,
    ) -> Pin<
        Box<
            dyn std::future::Future<Output = Result<SymbolView, SubscriptionControlError>>
                + Send
                + '_,
        >,
    >;

    fn add_interests_for_subscriber(
        &self,
        subscriber_id: SubscriberId,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<
        Box<
            dyn std::future::Future<Output = Result<Vec<BasicQuote>, SubscriptionControlError>>
                + Send
                + '_,
        >,
    >;

    fn unsubscribe(
        &self,
        subscriber_id: SubscriberId,
        security: Security,
        sub_type: SubType,
    ) -> Pin<Box<dyn std::future::Future<Output = Result<(), SubscriptionControlError>> + Send + '_>>;
}
