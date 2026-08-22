use std::{
    collections::{BTreeMap, BTreeSet},
    time::{SystemTime, UNIX_EPOCH},
};

pub const MAX_TICKER_VIEW_LIMIT: usize = 500;
pub const MAX_CANDLES_VIEW_LIMIT: usize = 1000;

use crate::daemon::{SubscriptionKey, SubscriptionTable};
use moo::api::{
    BasicQuote, CandlesView, DataFreshness, FeedDataStatus, GetCandlesResult, GetTickerResult,
    GetTimelineResult, KlineFeedStatus, KlinePeriod, Market, MarketDataFeed, OrderBookSnapshot,
    OrderBookView, QuoteView, Security, SubType, SymbolDisplay, SymbolFeedStatus, SymbolView,
    SymbolViewWarning, TickerView, TimelineView, WatchlistGroupView, WatchlistSnapshot,
    WatchlistSymbolView, WatchlistView,
};

pub(crate) fn watchlist_view_from_snapshot(
    snapshot: &WatchlistSnapshot,
    snapshots: impl Fn(&Security) -> Option<BasicQuote>,
    is_subscribed: impl Fn(&Security, SubType) -> bool,
    has_basic_quote_lease: impl Fn(&Security) -> bool,
) -> WatchlistView {
    let mut symbols_by_group = BTreeMap::<String, Vec<WatchlistSymbolView>>::new();
    let mut unique_symbols = BTreeSet::<String>::new();

    for item in &snapshot.items {
        unique_symbols.insert(symbol_key(&item.security));
        for group in &item.groups {
            let quote = snapshots(&item.security);
            let subscribed = is_subscribed(&item.security, SubType::Basic);
            let has_lease = has_basic_quote_lease(&item.security);
            let freshness = quote.as_ref().and_then(basic_quote_freshness);
            symbols_by_group
                .entry(group.clone())
                .or_default()
                .push(WatchlistSymbolView {
                    symbol: item.security.clone(),
                    display: symbol_display(&item.security, item.name.clone()),
                    subscribed,
                    quote_status: basic_quote_feed_status(has_lease, quote.is_some()),
                    freshness,
                });
        }
    }

    let groups = snapshot
        .groups
        .iter()
        .map(|group| {
            let symbols = symbols_by_group.remove(&group.name).unwrap_or_default();
            WatchlistGroupView {
                name: group.name.clone(),
                group_type: group.group_type.clone(),
                symbol_count: symbols.len(),
                symbols,
            }
        })
        .collect::<Vec<_>>();

    WatchlistView {
        source: snapshot.source.clone(),
        load_status: snapshot.load_status,
        groups,
        total_symbols: unique_symbols.len(),
        subscribed_count: snapshot.subscribed_from_watchlist.len(),
        warnings: snapshot.warnings.clone(),
    }
}

pub(crate) fn symbol_view(
    security: Security,
    quote: Option<BasicQuote>,
    order_book_present: bool,
    ticker_present: bool,
    timeline_present: bool,
    rolling_3m_pct: Option<f64>,
    feed_requested: impl Fn(&MarketDataFeed) -> bool,
) -> SymbolView {
    let display = symbol_display(&security, quote.as_ref().and_then(|q| q.name.clone()));
    let quote_view = quote.as_ref().map(quote_view);
    let freshness = quote.as_ref().and_then(basic_quote_freshness);
    let basic_quote =
        basic_quote_feed_status(feed_requested(&MarketDataFeed::BasicQuote), quote.is_some());
    let order_book = order_book_feed_status(
        feed_requested(&MarketDataFeed::OrderBook),
        order_book_present,
    );
    let kline = KlinePeriod::all()
        .into_iter()
        .map(|period| {
            let feed = MarketDataFeed::Kline { period };
            KlineFeedStatus {
                period,
                status: if feed_requested(&feed) {
                    FeedDataStatus::SubscribedNoData
                } else {
                    FeedDataStatus::NotRequested
                },
            }
        })
        .collect();

    SymbolView {
        symbol: security,
        display,
        quote: quote_view,
        feed_status: SymbolFeedStatus {
            basic_quote,
            order_book,
            ticker: ticker_feed_status(feed_requested(&MarketDataFeed::Ticker), ticker_present),
            timeline: timeline_feed_status(
                feed_requested(&MarketDataFeed::Timeline),
                timeline_present,
            ),
            kline,
        },
        freshness,
        warnings: Vec::<SymbolViewWarning>::new(),
        // R3M-003 — valid Rolling 3-Minute percentage resolved by the caller
        // from the daemon rolling store for this same quote.
        rolling_3m_pct,
    }
}

pub(crate) fn order_book_view(
    security: Security,
    snapshot: Option<OrderBookSnapshot>,
    requested: bool,
) -> OrderBookView {
    let has_snapshot = snapshot.is_some();
    if let Some(snapshot) = snapshot {
        OrderBookView {
            symbol: security,
            bids: snapshot.bids,
            asks: snapshot.asks,
            update_time: snapshot.update_time,
            freshness: snapshot.freshness,
            status: order_book_feed_status(requested, has_snapshot),
        }
    } else {
        OrderBookView {
            symbol: security,
            bids: Vec::new(),
            asks: Vec::new(),
            update_time: None,
            freshness: None,
            status: order_book_feed_status(requested, has_snapshot),
        }
    }
}

pub(crate) fn ticker_view(
    security: Security,
    ticker: Option<&GetTickerResult>,
    requested: bool,
    limit: usize,
) -> TickerView {
    let clamped_limit = limit.min(MAX_TICKER_VIEW_LIMIT);
    let has_ticker = ticker.is_some();
    if let Some(ticker) = ticker {
        TickerView {
            symbol: security,
            items: ticker.items.iter().take(clamped_limit).cloned().collect(),
            freshness: ticker.freshness.clone(),
            status: ticker_feed_status(requested, has_ticker),
        }
    } else {
        TickerView {
            symbol: security,
            items: Vec::new(),
            freshness: None,
            status: ticker_feed_status(requested, has_ticker),
        }
    }
}

pub(crate) fn candles_view(
    security: Security,
    period: KlinePeriod,
    candles: Option<&GetCandlesResult>,
    requested: bool,
    limit: usize,
) -> CandlesView {
    let clamped_limit = limit.min(MAX_CANDLES_VIEW_LIMIT);
    let has_candles = candles.is_some();
    if let Some(candles) = candles {
        CandlesView {
            symbol: security,
            period,
            items: candles
                .candles
                .iter()
                .take(clamped_limit)
                .cloned()
                .collect(),
            freshness: candles.freshness.clone(),
            status: kline_feed_status(requested, has_candles),
        }
    } else {
        CandlesView {
            symbol: security,
            period,
            items: Vec::new(),
            freshness: None,
            status: kline_feed_status(requested, has_candles),
        }
    }
}

pub(crate) fn timeline_view(
    security: Security,
    timeline: Option<&GetTimelineResult>,
    requested: bool,
) -> TimelineView {
    let has_timeline = timeline.is_some();
    if let Some(timeline) = timeline {
        TimelineView {
            symbol: security.clone(),
            items: timeline.points.clone(),
            freshness: timeline.freshness.clone(),
            status: timeline_feed_status(requested, has_timeline),
            session: timeline.session.clone(),
        }
    } else {
        TimelineView {
            symbol: security,
            items: Vec::new(),
            freshness: None,
            status: timeline_feed_status(requested, has_timeline),
            session: None,
        }
    }
}

/// Compute BasicQuote feed status based on active lease and cached quote.
///
/// | Active lease | Cached quote | Status |
/// |-------------|-------------|--------|
/// | no          | no          | `NotRequested` |
/// | yes         | no          | `SubscribedNoData` |
/// | yes         | yes         | `Live` |
/// | no          | yes         | `NotRequested` (quote returned but not marked live) |
pub(crate) fn basic_quote_feed_status(has_active_lease: bool, has_quote: bool) -> FeedDataStatus {
    if has_active_lease && has_quote {
        FeedDataStatus::Live
    } else if has_active_lease {
        FeedDataStatus::SubscribedNoData
    } else {
        FeedDataStatus::NotRequested
    }
}

pub(crate) fn order_book_feed_status(
    has_active_lease: bool,
    has_order_book: bool,
) -> FeedDataStatus {
    if has_active_lease && has_order_book {
        FeedDataStatus::Live
    } else if has_active_lease {
        FeedDataStatus::SubscribedNoData
    } else {
        FeedDataStatus::NotRequested
    }
}

pub(crate) fn ticker_feed_status(has_active_lease: bool, has_ticker: bool) -> FeedDataStatus {
    if has_active_lease && has_ticker {
        FeedDataStatus::Live
    } else if has_active_lease {
        FeedDataStatus::SubscribedNoData
    } else {
        FeedDataStatus::NotRequested
    }
}

pub(crate) fn timeline_feed_status(has_active_lease: bool, has_timeline: bool) -> FeedDataStatus {
    if has_active_lease && has_timeline {
        FeedDataStatus::Live
    } else if has_active_lease {
        FeedDataStatus::SubscribedNoData
    } else {
        FeedDataStatus::NotRequested
    }
}

pub(crate) fn kline_feed_status(has_active_lease: bool, has_candles: bool) -> FeedDataStatus {
    if has_active_lease && has_candles {
        FeedDataStatus::Live
    } else if has_active_lease {
        FeedDataStatus::SubscribedNoData
    } else {
        FeedDataStatus::NotRequested
    }
}

pub(crate) fn basic_quote_requested(feeds: &[MarketDataFeed]) -> bool {
    feeds.contains(&MarketDataFeed::BasicQuote)
}

pub(crate) fn ticker_requested(feeds: &[MarketDataFeed]) -> bool {
    feeds.contains(&MarketDataFeed::Ticker)
}

pub(crate) fn order_book_requested(feeds: &[MarketDataFeed]) -> bool {
    feeds.contains(&MarketDataFeed::OrderBook)
}

pub(crate) fn is_basic_subscribed(
    table: &SubscriptionTable,
    restored: &std::collections::HashSet<SubscriptionKey>,
    security: &Security,
) -> bool {
    table.is_interested(security, SubType::Basic)
        || restored.contains(&SubscriptionKey::new(security.clone(), SubType::Basic))
}

fn symbol_display(security: &Security, name: Option<String>) -> SymbolDisplay {
    let market = match &security.market {
        Market::Us => "US".to_string(),
        Market::Hk => "HK".to_string(),
        Market::Cn => "CN".to_string(),
        Market::Unknown(value) => value.clone(),
    };
    SymbolDisplay {
        market: market.clone(),
        code: security.code.clone(),
        name,
        label: format!("{market}.{}", security.code),
    }
}

/// Canonical MOOMOO market-timestamp conversion shared by freshness and the
/// Rolling 3-Minute store (R3M-002): epoch-seconds `f64` → integer
/// milliseconds. Returns `None` for missing/non-finite/negative inputs;
/// out-of-range finite values saturate on the cast like the original
/// freshness expression.
pub(crate) fn basic_quote_market_timestamp_ms(update_timestamp: f64) -> Option<i64> {
    if !update_timestamp.is_finite() || update_timestamp < 0.0 {
        return None;
    }
    Some((update_timestamp * 1000.0).round() as i64)
}

fn basic_quote_freshness(quote: &BasicQuote) -> Option<DataFreshness> {
    let last_update_ms = basic_quote_market_timestamp_ms(quote.update_timestamp?)?;
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis().min(i64::MAX as u128) as i64);
    let age_ms = now_ms.map(|now| now.saturating_sub(last_update_ms).max(0));
    Some(DataFreshness {
        last_update_ms: Some(last_update_ms),
        age_ms,
        // Phase 033 exposes safe timestamp freshness only. No stale threshold
        // policy is enforced yet, so use a sentinel max duration and keep live
        // data from being marked stale.
        stale_after_ms: i64::MAX,
        is_stale: false,
    })
}

fn quote_view(quote: &BasicQuote) -> QuoteView {
    QuoteView {
        last_price: display_f64(quote.cur_price),
        open_price: display_f64(quote.open_price),
        high_price: display_f64(quote.high_price),
        low_price: display_f64(quote.low_price),
        prev_close_price: display_f64(quote.last_close_price),
        volume: Some(quote.volume),
        turnover: display_f64(quote.turnover),
        change: display_f64(quote.change()),
        change_rate: quote.change_percent().and_then(display_f64),
        update_time: quote.update_time.clone(),
    }
}

fn display_f64(value: f64) -> Option<String> {
    if value.is_finite() {
        Some(format!("{value:.6}"))
    } else {
        None
    }
}

fn symbol_key(security: &Security) -> String {
    format!("{:?}:{}", security.market, security.code)
}
