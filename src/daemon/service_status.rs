use std::collections::HashSet;

use crate::{
    api::MarketDataFeed,
    daemon::{
        BasicQuotePolicyStats, KlinePolicyStats, OrderBookPolicyStats, SubscriptionKey,
        TickerPolicyStats, TimelinePolicyStats,
    },
};

use super::Inner;

pub(super) fn union_subscription_keys(inner: &Inner) -> HashSet<SubscriptionKey> {
    let mut keys = inner.table.keys().into_iter().collect::<HashSet<_>>();
    keys.extend(inner.restored_subscriptions.iter().cloned());
    keys
}

pub(super) fn basic_quote_policy_stats_from_inner(inner: &Inner) -> BasicQuotePolicyStats {
    BasicQuotePolicyStats {
        active_lease_count: inner
            .feed_leases
            .lease_count_for_feed(&MarketDataFeed::BasicQuote),
        active_symbol_count: inner
            .feed_leases
            .active_symbol_count_for_feed(&MarketDataFeed::BasicQuote),
        opend_subscribed_count: inner.basic_quote_opend_subscribed.len(),
        pending_unsubscribe_count: inner.basic_quote_pending_unsubscribes.len(),
        subscribe_failed_count: inner.basic_quote_subscribe_failed.len(),
        unsubscribe_failed_count: inner.basic_quote_unsubscribe_failed.len(),
    }
}

pub(super) fn order_book_policy_stats_from_inner(inner: &Inner) -> OrderBookPolicyStats {
    OrderBookPolicyStats {
        active_lease_count: inner
            .feed_leases
            .lease_count_for_feed(&MarketDataFeed::OrderBook),
        active_symbol_count: inner
            .feed_leases
            .active_symbol_count_for_feed(&MarketDataFeed::OrderBook),
        backend_subscribed_count: inner.order_book_opend_subscribed.len(),
        pending_unsubscribe_count: inner.order_book_pending_unsubscribes.len(),
        subscribe_failed_count: inner.order_book_subscribe_failed.len(),
        unsubscribe_failed_count: inner.order_book_unsubscribe_failed.len(),
    }
}

pub(super) fn ticker_policy_stats_from_inner(inner: &Inner) -> TickerPolicyStats {
    TickerPolicyStats {
        active_lease_count: inner
            .feed_leases
            .lease_count_for_feed(&MarketDataFeed::Ticker),
        active_symbol_count: inner
            .feed_leases
            .active_symbol_count_for_feed(&MarketDataFeed::Ticker),
        backend_subscribed_count: inner.ticker_opend_subscribed.len(),
        pending_unsubscribe_count: inner.ticker_pending_unsubscribes.len(),
        subscribe_failed_count: inner.ticker_subscribe_failed.len(),
        unsubscribe_failed_count: inner.ticker_unsubscribe_failed.len(),
    }
}

pub(super) fn kline_policy_stats_from_inner(inner: &Inner) -> KlinePolicyStats {
    KlinePolicyStats {
        active_lease_count: inner.feed_leases.kline_lease_count(),
        active_symbol_count: inner.feed_leases.kline_active_symbols().len(),
        active_symbol_period_count: inner.kline_opend_subscribed.len(),
        backend_subscribed_count: inner.kline_opend_subscribed.len(),
        pending_unsubscribe_count: inner.kline_pending_unsubscribes.len(),
        subscribe_failed_count: inner.kline_subscribe_failed.len(),
        unsubscribe_failed_count: inner.kline_unsubscribe_failed.len(),
    }
}

pub(super) fn timeline_policy_stats_from_inner(inner: &Inner) -> TimelinePolicyStats {
    TimelinePolicyStats {
        active_lease_count: inner
            .feed_leases
            .lease_count_for_feed(&MarketDataFeed::Timeline),
        active_symbol_count: inner
            .feed_leases
            .active_symbol_count_for_feed(&MarketDataFeed::Timeline),
        backend_subscribed_count: inner.timeline_opend_subscribed.len(),
        pending_unsubscribe_count: inner.timeline_pending_unsubscribes.len(),
        subscribe_failed_count: inner.timeline_subscribe_failed.len(),
        unsubscribe_failed_count: inner.timeline_unsubscribe_failed.len(),
    }
}
