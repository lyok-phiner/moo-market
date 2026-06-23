use std::collections::{BTreeMap, BTreeSet, HashSet};

pub const MAX_TICKER_VIEW_LIMIT: usize = 500;
pub const MAX_CANDLES_VIEW_LIMIT: usize = 1000;

use crate::{
    api::{
        BasicQuote, CandlesView, DataFreshness, FeedDataStatus, KlineFeedStatus, KlinePeriod,
        Market, MarketDataFeed, OrderBookView, QuoteView, Security, SubType, SymbolDisplay,
        SymbolFeedStatus, SymbolView, SymbolViewWarning, TickerView, TimelineView,
        WatchlistGroupView, WatchlistSnapshot, WatchlistSymbolView, WatchlistView,
    },
    daemon::{SubscriptionKey, SubscriptionTable},
};

pub(crate) fn watchlist_view_from_snapshot(
    snapshot: &WatchlistSnapshot,
    snapshots: impl Fn(&Security) -> Option<BasicQuote>,
    is_subscribed: impl Fn(&Security, SubType) -> bool,
) -> WatchlistView {
    let mut symbols_by_group = BTreeMap::<String, Vec<WatchlistSymbolView>>::new();
    let mut unique_symbols = BTreeSet::<String>::new();

    for item in &snapshot.items {
        unique_symbols.insert(symbol_key(&item.security));
        for group in &item.groups {
            let quote = snapshots(&item.security);
            let subscribed = is_subscribed(&item.security, SubType::Basic);
            symbols_by_group
                .entry(group.clone())
                .or_default()
                .push(WatchlistSymbolView {
                    symbol: item.security.clone(),
                    display: symbol_display(&item.security, item.name.clone()),
                    subscribed,
                    quote_status: quote_status(quote.as_ref(), subscribed),
                    freshness: None,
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
    basic_subscribed: bool,
    feed_requested: impl Fn(&MarketDataFeed) -> bool,
) -> SymbolView {
    let display = symbol_display(&security, quote.as_ref().and_then(|q| q.name.clone()));
    let quote_view = quote.as_ref().map(quote_view);
    let basic_quote = quote_status(
        quote.as_ref(),
        basic_subscribed || feed_requested(&MarketDataFeed::BasicQuote),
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
            order_book: feed_status_without_data(&MarketDataFeed::OrderBook, &feed_requested),
            ticker: feed_status_without_data(&MarketDataFeed::Ticker, &feed_requested),
            timeline: feed_status_without_data(&MarketDataFeed::Timeline, &feed_requested),
            kline,
        },
        freshness: None::<DataFreshness>,
        warnings: Vec::<SymbolViewWarning>::new(),
    }
}

pub(crate) fn order_book_view(security: Security, requested: bool) -> OrderBookView {
    OrderBookView {
        symbol: security,
        bids: Vec::new(),
        asks: Vec::new(),
        update_time: None,
        freshness: None,
        status: feed_status_for_empty_cache(requested),
    }
}

pub(crate) fn ticker_view(security: Security, requested: bool, limit: usize) -> TickerView {
    let _clamped_limit = limit.min(MAX_TICKER_VIEW_LIMIT);
    TickerView {
        symbol: security,
        items: Vec::new(),
        freshness: None,
        status: feed_status_for_empty_cache(requested),
    }
}

pub(crate) fn candles_view(
    security: Security,
    period: KlinePeriod,
    requested: bool,
    limit: usize,
) -> CandlesView {
    let _clamped_limit = limit.min(MAX_CANDLES_VIEW_LIMIT);
    CandlesView {
        symbol: security,
        period,
        items: Vec::new(),
        freshness: None,
        status: feed_status_for_empty_cache(requested),
    }
}

pub(crate) fn timeline_view(security: Security, requested: bool) -> TimelineView {
    TimelineView {
        symbol: security,
        items: Vec::new(),
        freshness: None,
        status: feed_status_for_empty_cache(requested),
    }
}

pub(crate) fn feed_keys(
    symbol: &Security,
    feeds: &[MarketDataFeed],
) -> HashSet<(Security, MarketDataFeed)> {
    feeds
        .iter()
        .cloned()
        .map(|feed| (symbol.clone(), feed))
        .collect()
}

pub(crate) fn basic_quote_requested(feeds: &[MarketDataFeed]) -> bool {
    feeds.contains(&MarketDataFeed::BasicQuote)
}

pub(crate) fn is_basic_subscribed(
    table: &SubscriptionTable,
    restored: &std::collections::HashSet<SubscriptionKey>,
    security: &Security,
) -> bool {
    table.is_interested(security, SubType::Basic)
        || restored.contains(&SubscriptionKey::new(security.clone(), SubType::Basic))
}

fn feed_status_for_empty_cache(requested: bool) -> FeedDataStatus {
    if requested {
        FeedDataStatus::SubscribedNoData
    } else {
        FeedDataStatus::NotRequested
    }
}

fn feed_status_without_data(
    feed: &MarketDataFeed,
    feed_requested: &impl Fn(&MarketDataFeed) -> bool,
) -> FeedDataStatus {
    feed_status_for_empty_cache(feed_requested(feed))
}

fn quote_status(quote: Option<&BasicQuote>, subscribed: bool) -> FeedDataStatus {
    if quote.is_some() {
        FeedDataStatus::Live
    } else if subscribed {
        FeedDataStatus::SubscribedNoData
    } else {
        FeedDataStatus::NotRequested
    }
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

fn quote_view(quote: &BasicQuote) -> QuoteView {
    QuoteView {
        last_price: display_f64(quote.cur_price),
        open_price: display_f64(quote.open_price),
        high_price: display_f64(quote.high_price),
        low_price: display_f64(quote.low_price),
        prev_close_price: display_f64(quote.last_close_price),
        volume: Some(quote.volume),
        turnover: display_f64(quote.turnover),
        change: display_f64(quote.cur_price - quote.last_close_price),
        change_rate: if quote.last_close_price == 0.0 {
            None
        } else {
            display_f64((quote.cur_price - quote.last_close_price) / quote.last_close_price * 100.0)
        },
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
