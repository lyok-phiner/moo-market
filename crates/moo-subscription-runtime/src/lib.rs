//! moo-subscription-runtime (000S.16): daemon subscription and feed-lease core.
//!
//! Owns SubscriptionTable, FeedLeaseTable, SubscriberId, SubscriptionKey,
//! reference counting, client-scoped cleanup, zero-client retention policy,
//! and lease lifecycle. It has no TUI, process-lifecycle, MarketDataService,
//! or OpenD-transport ownership.

mod feed_lease;
mod subscription_capability;
mod subscription_table;

pub use feed_lease::{BasicQuoteFeedPolicyState, FeedLeaseOwner, FeedLeaseTable};
pub use moo_domain::MarketDataFeed;
pub use subscription_capability::{
    SubscriptionControlCapability, SubscriptionControlError, SubscriptionLease,
};
pub use subscription_table::{
    PersistedSubscription, SubscriberId, SubscriptionKey, SubscriptionTable,
};
