// Bootstrap probe binary: one-shot request/response checks only.
//
// Architecture:
// - One-shot IPC requests to daemon (get status, watchlist, feeds, views)
// - Bounded refresh cycles, then exits
// - Does NOT subscribe to live event stream (no live subscription)
// - Does NOT access OpenD directly
// - Does NOT provide a live GUI
//
// Flow:
//   1. Connect to daemon IPC
//   2. GetStatus
//   3. GetWatchlistView
//   4. Select symbol (first from first non-empty group, or US.AAPL fallback)
//   5. EnsureSymbolFeeds for all display feeds
//   6. Run bounded refresh cycles (GetSymbolView, GetOrderBookView, GetTickerView,
//      GetCandlesView, GetTimelineView)
//   7. ReleaseSymbolFeeds before exit

use std::time::Duration;

use moo::{
    gui::{first_watchlist_symbol, format_symbol},
    ipc::{
        read_framed_message, write_framed_message, IpcCodec, JsonIpcCodec, DEFAULT_MAX_FRAME_LEN,
    },
    IpcMessage, IpcRequest, IpcResponse, KlinePeriod, KlinePolicyStats, Market, MarketDataFeed, Security,
    OrderBookPolicyStats, TickerPolicyStats, TimelinePolicyStats,
};
use tokio::net::UnixStream;

// ---------------------------------------------------------------------------
// Refresh configuration (preserved from Phase 026)
// ---------------------------------------------------------------------------

pub const DEFAULT_SOCKET_PATH: &str = "/tmp/moo.sock";

pub const DEFAULT_REFRESH_CYCLES: usize = 1;
pub const DEFAULT_REFRESH_INTERVAL_MS: u64 = 1000;
pub const DEFAULT_TICKER_LIMIT: usize = 50;
pub const DEFAULT_CANDLE_LIMIT: usize = 100;
pub const DEFAULT_KLINE_PERIOD: KlinePeriod = KlinePeriod::Min1;

pub const MAX_REFRESH_CYCLES: usize = 100;
pub const MIN_REFRESH_INTERVAL_MS: u64 = 100;
pub const MAX_REFRESH_INTERVAL_MS: u64 = 60_000;
pub const MAX_TICKER_LIMIT: usize = 500;
pub const MAX_CANDLE_LIMIT: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuiRefreshConfig {
    pub socket_path: String,
    pub refresh_cycles: usize,
    pub refresh_interval_ms: u64,
    pub ticker_limit: usize,
    pub candle_limit: usize,
    pub kline_period: KlinePeriod,
}

impl GuiRefreshConfig {
    pub fn from_env() -> Self {
        let socket_path = env_or("MOO_IPC_SOCKET_PATH", DEFAULT_SOCKET_PATH);

        let refresh_cycles = env_or("MOO_GUI_REFRESH_CYCLES", "")
            .parse::<usize>()
            .ok()
            .map(clamp_cycles)
            .unwrap_or(DEFAULT_REFRESH_CYCLES);

        let refresh_interval_ms = env_or("MOO_GUI_REFRESH_INTERVAL_MS", "")
            .parse::<u64>()
            .ok()
            .map(clamp_interval_ms)
            .unwrap_or(DEFAULT_REFRESH_INTERVAL_MS);

        let ticker_limit = env_or("MOO_GUI_TICKER_LIMIT", "")
            .parse::<usize>()
            .ok()
            .map(clamp_ticker_limit)
            .unwrap_or(DEFAULT_TICKER_LIMIT);

        let candle_limit = env_or("MOO_GUI_CANDLE_LIMIT", "")
            .parse::<usize>()
            .ok()
            .map(clamp_candle_limit)
            .unwrap_or(DEFAULT_CANDLE_LIMIT);

        let kline_period = parse_kline_period_env().unwrap_or(DEFAULT_KLINE_PERIOD);

        Self {
            socket_path,
            refresh_cycles,
            refresh_interval_ms,
            ticker_limit,
            candle_limit,
            kline_period,
        }
    }
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

pub fn clamp_cycles(v: usize) -> usize {
    v.min(MAX_REFRESH_CYCLES)
}

pub fn clamp_interval_ms(v: u64) -> u64 {
    v.clamp(MIN_REFRESH_INTERVAL_MS, MAX_REFRESH_INTERVAL_MS)
}

pub fn clamp_ticker_limit(v: usize) -> usize {
    v.min(MAX_TICKER_LIMIT)
}

pub fn clamp_candle_limit(v: usize) -> usize {
    v.min(MAX_CANDLE_LIMIT)
}

pub fn parse_kline_period_str(s: &str) -> Option<KlinePeriod> {
    match s.trim().to_ascii_lowercase().as_str() {
        "min1" => Some(KlinePeriod::Min1),
        "min5" => Some(KlinePeriod::Min5),
        "min15" => Some(KlinePeriod::Min15),
        "min30" => Some(KlinePeriod::Min30),
        "day" => Some(KlinePeriod::Day),
        "week" => Some(KlinePeriod::Week),
        "month" => Some(KlinePeriod::Month),
        _ => None,
    }
}

fn parse_kline_period_env() -> Option<KlinePeriod> {
    let val = std::env::var("MOO_GUI_KLINE_PERIOD").ok()?;
    parse_kline_period_str(&val)
}

pub fn display_feeds(period: KlinePeriod) -> Vec<MarketDataFeed> {
    vec![
        MarketDataFeed::BasicQuote,
        MarketDataFeed::OrderBook,
        MarketDataFeed::Ticker,
        MarketDataFeed::Kline { period },
        MarketDataFeed::Timeline,
    ]
}

pub fn basic_quote_policy_lines(stats: &moo::BasicQuotePolicyStats) -> [String; 6] {
    [
        format!(
            "basic_quote_policy_active_leases={}",
            stats.active_lease_count
        ),
        format!(
            "basic_quote_policy_active_symbols={}",
            stats.active_symbol_count
        ),
        format!(
            "basic_quote_policy_subscribed_symbols={}",
            stats.backend_subscribed_count()
        ),
        format!(
            "basic_quote_policy_pending_unsubscribes={}",
            stats.pending_unsubscribe_count
        ),
        format!(
            "basic_quote_policy_subscribe_failures={}",
            stats.subscribe_failed_count
        ),
        format!(
            "basic_quote_policy_unsubscribe_failures={}",
            stats.unsubscribe_failed_count
        ),
    ]
}

pub fn order_book_policy_lines(stats: &OrderBookPolicyStats) -> [String; 6] {
    [
        format!(
            "order_book_policy_active_leases={}",
            stats.active_lease_count
        ),
        format!(
            "order_book_policy_active_symbols={}",
            stats.active_symbol_count
        ),
        format!(
            "order_book_policy_subscribed_symbols={}",
            stats.backend_subscribed_count
        ),
        format!(
            "order_book_policy_pending_unsubscribes={}",
            stats.pending_unsubscribe_count
        ),
        format!(
            "order_book_policy_subscribe_failures={}",
            stats.subscribe_failed_count
        ),
        format!(
            "order_book_policy_unsubscribe_failures={}",
            stats.unsubscribe_failed_count
        ),
    ]
}

pub fn ticker_policy_lines(stats: &TickerPolicyStats) -> [String; 6] {
    [
        format!("ticker_policy_active_leases={}", stats.active_lease_count),
        format!("ticker_policy_active_symbols={}", stats.active_symbol_count),
        format!(
            "ticker_policy_subscribed_symbols={}",
            stats.backend_subscribed_count
        ),
        format!(
            "ticker_policy_pending_unsubscribes={}",
            stats.pending_unsubscribe_count
        ),
        format!(
            "ticker_policy_subscribe_failures={}",
            stats.subscribe_failed_count
        ),
        format!(
            "ticker_policy_unsubscribe_failures={}",
            stats.unsubscribe_failed_count
        ),
    ]
}

pub fn kline_policy_lines(stats: &KlinePolicyStats) -> [String; 7] {
    [
        format!("kline_policy_active_leases={}", stats.active_lease_count),
        format!("kline_policy_active_symbols={}", stats.active_symbol_count),
        format!(
            "kline_policy_active_symbol_periods={}",
            stats.active_symbol_period_count
        ),
        format!(
            "kline_policy_subscribed_count={}",
            stats.backend_subscribed_count
        ),
        format!(
            "kline_policy_pending_unsubscribes={}",
            stats.pending_unsubscribe_count
        ),
        format!(
            "kline_policy_subscribe_failures={}",
            stats.subscribe_failed_count
        ),
        format!(
            "kline_policy_unsubscribe_failures={}",
            stats.unsubscribe_failed_count
        ),
    ]
}

pub fn timeline_policy_lines(stats: &TimelinePolicyStats) -> [String; 6] {
    [
        format!("timeline_policy_active_leases={}", stats.active_lease_count),
        format!(
            "timeline_policy_active_symbols={}",
            stats.active_symbol_count
        ),
        format!(
            "timeline_policy_subscribed_symbols={}",
            stats.backend_subscribed_count
        ),
        format!(
            "timeline_policy_pending_unsubscribes={}",
            stats.pending_unsubscribe_count
        ),
        format!(
            "timeline_policy_subscribe_failures={}",
            stats.subscribe_failed_count
        ),
        format!(
            "timeline_policy_unsubscribe_failures={}",
            stats.unsubscribe_failed_count
        ),
    ]
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------

#[tokio::main]
async fn main() {
    if let Err(err) = run().await {
        eprintln!("moo-gui-bootstrap failed: {err}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let config = GuiRefreshConfig::from_env();
    let codec = JsonIpcCodec;

    println!("moo-gui bootstrap");
    println!("socket_path={}", config.socket_path);
    println!("refresh_cycles={}", config.refresh_cycles);
    println!("refresh_interval_ms={}", config.refresh_interval_ms);
    println!("ticker_limit={}", config.ticker_limit);
    println!("candle_limit={}", config.candle_limit);
    println!("kline_period={:?}", config.kline_period);

    // 1. GetStatus — confirm daemon is alive and responsive
    let status = send_recv(
        &config.socket_path,
        &codec,
        IpcRequest::GetStatus {
            request_id: Some(1),
        },
    )
    .await?;
    match &status {
        IpcResponse::Status { status, .. } => {
            println!(
                "status: subscriber_count={} subscription_count={} pending_unsubscribe={}",
                status.subscriber_count,
                status.subscription_count,
                status.pending_unsubscribe_count
            );
            for line in basic_quote_policy_lines(&status.basic_quote_policy) {
                println!("{line}");
            }
            for line in order_book_policy_lines(&status.order_book_policy) {
                println!("{line}");
            }
            for line in ticker_policy_lines(&status.ticker_policy) {
                println!("{line}");
            }
            for line in kline_policy_lines(&status.kline_policy) {
                println!("{line}");
            }
            for line in timeline_policy_lines(&status.timeline_policy) {
                println!("{line}");
            }
        }
        other => return Err(format!("unexpected status response: {other:?}").into()),
    }

    // 2. GetWatchlistView — retrieve current daemon watchlist projection
    let wl_resp = send_recv(
        &config.socket_path,
        &codec,
        IpcRequest::GetWatchlistView {
            request_id: Some(2),
        },
    )
    .await?;
    let watchlist_view = match &wl_resp {
        IpcResponse::WatchlistView { view, .. } => {
            println!("watchlist_source={:?}", view.source);
            println!("watchlist_groups={}", view.groups.len());
            view
        }
        other => return Err(format!("unexpected watchlist response: {other:?}").into()),
    };

    // 3. Select symbol
    // Probe-only fallback: use AAPL when watchlist is empty so the probe
    // can exercise request/response paths even without server symbols.
    let symbol = first_watchlist_symbol(watchlist_view)
        .unwrap_or_else(|| Security::new(Market::Us, "AAPL"));
    println!("selected_symbol={}", format_symbol(&symbol));

    // 4. EnsureSymbolFeeds — express display intent for the selected symbol
    let feeds = display_feeds(config.kline_period);
    let ensure_resp = send_recv(
        &config.socket_path,
        &codec,
        IpcRequest::EnsureSymbolFeeds {
            request_id: Some(10),
            symbol: symbol.clone(),
            feeds: feeds.clone(),
        },
    )
    .await?;
    match &ensure_resp {
        IpcResponse::SymbolFeedsAck { .. } => {
            println!("ensure_feeds_ack=ok");
        }
        other => return Err(format!("unexpected ensure_feeds response: {other:?}").into()),
    }

    // 5. Bounded refresh cycles
    for cycle in 1..=config.refresh_cycles {
        println!("cycle={cycle}");

        // 5a. GetSymbolView
        let sym_resp = send_recv(
            &config.socket_path,
            &codec,
            IpcRequest::GetSymbolView {
                request_id: Some(20),
                symbol: symbol.clone(),
            },
        )
        .await?;
        match &sym_resp {
            IpcResponse::SymbolView { view, .. } => {
                println!("symbol_quote_status={:?}", view.feed_status.basic_quote);
                println!("quote_present={}", view.quote.is_some());
            }
            IpcResponse::SymbolViewError { message, .. } => {
                println!("symbol_view_error={message}");
            }
            other => return Err(format!("unexpected SymbolView response: {other:?}").into()),
        }

        // 5b. GetOrderBookView
        let ob_resp = send_recv(
            &config.socket_path,
            &codec,
            IpcRequest::GetOrderBookView {
                request_id: Some(21),
                symbol: symbol.clone(),
            },
        )
        .await?;
        match &ob_resp {
            IpcResponse::OrderBookView { view, .. } => {
                println!(
                    "order_book_status={:?} bids={} asks={}",
                    view.status,
                    view.bids.len(),
                    view.asks.len()
                );
            }
            IpcResponse::MarketDataViewError { message, .. } => {
                println!("order_book_error={message}");
            }
            other => return Err(format!("unexpected OrderBookView response: {other:?}").into()),
        }

        // 5c. GetTickerView
        let ticker_resp = send_recv(
            &config.socket_path,
            &codec,
            IpcRequest::GetTickerView {
                request_id: Some(22),
                symbol: symbol.clone(),
                limit: config.ticker_limit,
            },
        )
        .await?;
        match &ticker_resp {
            IpcResponse::TickerView { view, .. } => {
                println!("ticker_status={:?} items={}", view.status, view.items.len());
            }
            IpcResponse::MarketDataViewError { message, .. } => {
                println!("ticker_error={message}");
            }
            other => return Err(format!("unexpected TickerView response: {other:?}").into()),
        }

        // 5d. GetCandlesView
        let candles_resp = send_recv(
            &config.socket_path,
            &codec,
            IpcRequest::GetCandlesView {
                request_id: Some(23),
                symbol: symbol.clone(),
                period: config.kline_period,
                limit: config.candle_limit,
            },
        )
        .await?;
        match &candles_resp {
            IpcResponse::CandlesView { view, .. } => {
                println!(
                    "candles_status={:?} period={:?} items={}",
                    view.status,
                    view.period,
                    view.items.len()
                );
            }
            IpcResponse::MarketDataViewError { message, .. } => {
                println!("candles_error={message}");
            }
            other => return Err(format!("unexpected CandlesView response: {other:?}").into()),
        }

        // 5e. GetTimelineView
        let tl_resp = send_recv(
            &config.socket_path,
            &codec,
            IpcRequest::GetTimelineView {
                request_id: Some(24),
                symbol: symbol.clone(),
            },
        )
        .await?;
        match &tl_resp {
            IpcResponse::TimelineView { view, .. } => {
                println!(
                    "timeline_status={:?} items={}",
                    view.status,
                    view.items.len()
                );
            }
            IpcResponse::MarketDataViewError { message, .. } => {
                println!("timeline_error={message}");
            }
            other => return Err(format!("unexpected TimelineView response: {other:?}").into()),
        }

        // Sleep between cycles (skip after last cycle)
        if cycle < config.refresh_cycles {
            tokio::time::sleep(Duration::from_millis(config.refresh_interval_ms)).await;
        }
    }

    // 6. ReleaseSymbolFeeds — clean up display intent before exit
    let release_resp = send_recv(
        &config.socket_path,
        &codec,
        IpcRequest::ReleaseSymbolFeeds {
            request_id: Some(30),
            symbol: symbol.clone(),
            feeds,
        },
    )
    .await?;
    match &release_resp {
        IpcResponse::SymbolFeedsAck { .. } => {
            println!("release_feeds_ack=ok");
        }
        other => return Err(format!("unexpected release_feeds response: {other:?}").into()),
    }

    println!("PASS");
    Ok(())
}

// ---------------------------------------------------------------------------
// IPC helper
// ---------------------------------------------------------------------------

async fn send_recv(
    socket_path: &str,
    codec: &JsonIpcCodec,
    request: IpcRequest,
) -> Result<IpcResponse, Box<dyn std::error::Error>> {
    let mut stream = UnixStream::connect(socket_path).await.map_err(|err| {
        format!(
            "cannot connect to daemon at {socket_path}: {err}. \
             Is the daemon running? Start it with `cargo run --bin moo-daemon` or \
             set MOO_IPC_SOCKET_PATH to point to a running daemon."
        )
    })?;
    let bytes = codec.encode(&IpcMessage::Request(request))?;
    write_framed_message(&mut stream, &bytes).await?;
    let bytes = read_framed_message(&mut stream, DEFAULT_MAX_FRAME_LEN).await?;
    match codec.decode(&bytes)? {
        IpcMessage::Response(response) => Ok(response),
        IpcMessage::Request(request) => Err(format!("unexpected request: {request:?}").into()),
        IpcMessage::Event(_) => Err("unexpected event message; only Requests are expected".into()),
    }
}

// ---------------------------------------------------------------------------
// Tests (preserved from Phase 026)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // --- Clamping tests ---

    #[test]
    fn clamp_cycles_accepts_valid_value() {
        assert_eq!(clamp_cycles(5), 5);
    }

    #[test]
    fn clamp_cycles_caps_at_max() {
        assert_eq!(clamp_cycles(MAX_REFRESH_CYCLES + 1), MAX_REFRESH_CYCLES);
    }

    #[test]
    fn clamp_interval_ms_accepts_valid_value() {
        assert_eq!(clamp_interval_ms(500), 500);
    }

    #[test]
    fn clamp_interval_ms_floor() {
        assert_eq!(clamp_interval_ms(0), MIN_REFRESH_INTERVAL_MS);
    }

    #[test]
    fn clamp_interval_ms_cap() {
        assert_eq!(clamp_interval_ms(999_999), MAX_REFRESH_INTERVAL_MS);
    }

    #[test]
    fn clamp_ticker_limit_accepts_valid() {
        assert_eq!(clamp_ticker_limit(100), 100);
    }

    #[test]
    fn clamp_ticker_limit_caps_at_max() {
        assert_eq!(clamp_ticker_limit(MAX_TICKER_LIMIT + 1), MAX_TICKER_LIMIT);
    }

    #[test]
    fn clamp_candle_limit_accepts_valid() {
        assert_eq!(clamp_candle_limit(200), 200);
    }

    #[test]
    fn clamp_candle_limit_caps_at_max() {
        assert_eq!(clamp_candle_limit(MAX_CANDLE_LIMIT + 1), MAX_CANDLE_LIMIT);
    }

    // --- kline period parsing tests ---

    #[test]
    fn parse_kline_period_str_all_variants() {
        assert_eq!(parse_kline_period_str("min1"), Some(KlinePeriod::Min1));
        assert_eq!(parse_kline_period_str("Min1"), Some(KlinePeriod::Min1));
        assert_eq!(parse_kline_period_str("MIN1"), Some(KlinePeriod::Min1));
        assert_eq!(parse_kline_period_str("min5"), Some(KlinePeriod::Min5));
        assert_eq!(parse_kline_period_str("min15"), Some(KlinePeriod::Min15));
        assert_eq!(parse_kline_period_str("min30"), Some(KlinePeriod::Min30));
        assert_eq!(parse_kline_period_str("day"), Some(KlinePeriod::Day));
        assert_eq!(parse_kline_period_str("week"), Some(KlinePeriod::Week));
        assert_eq!(parse_kline_period_str("month"), Some(KlinePeriod::Month));
    }

    #[test]
    fn parse_kline_period_str_unknown_returns_none() {
        assert_eq!(parse_kline_period_str("invalid"), None);
        assert_eq!(parse_kline_period_str(""), None);
        assert_eq!(parse_kline_period_str("min99"), None);
    }

    // --- display_feeds tests ---

    #[test]
    fn display_feeds_includes_all_five_expected_types() {
        let feeds = display_feeds(KlinePeriod::Min5);
        assert_eq!(feeds.len(), 5);
        assert!(feeds.contains(&MarketDataFeed::BasicQuote));
        assert!(feeds.contains(&MarketDataFeed::OrderBook));
        assert!(feeds.contains(&MarketDataFeed::Ticker));
        assert!(feeds.contains(&MarketDataFeed::Kline {
            period: KlinePeriod::Min5
        }));
        assert!(feeds.contains(&MarketDataFeed::Timeline));
    }

    #[test]
    fn display_feeds_uses_given_period() {
        let feeds = display_feeds(KlinePeriod::Day);
        assert!(feeds.contains(&MarketDataFeed::Kline {
            period: KlinePeriod::Day
        }));
        assert!(!feeds.contains(&MarketDataFeed::Kline {
            period: KlinePeriod::Min1
        }));
    }

    #[test]
    fn display_feeds_period_is_consistent() {
        let feeds = display_feeds(KlinePeriod::Week);
        let kline_count = feeds
            .iter()
            .filter(|f| matches!(f, MarketDataFeed::Kline { .. }))
            .count();
        assert_eq!(kline_count, 1);
    }

    #[test]
    fn basic_quote_policy_lines_are_readable_and_gui_safe() {
        let lines = basic_quote_policy_lines(&moo::BasicQuotePolicyStats::new(1, 2, 3, 4, 5, 6));
        assert_eq!(lines[0], "basic_quote_policy_active_leases=1");
        assert_eq!(lines[1], "basic_quote_policy_active_symbols=2");
        assert_eq!(lines[2], "basic_quote_policy_subscribed_symbols=3");
        assert_eq!(lines[3], "basic_quote_policy_pending_unsubscribes=4");
        assert_eq!(lines[4], "basic_quote_policy_subscribe_failures=5");
        assert_eq!(lines[5], "basic_quote_policy_unsubscribe_failures=6");
    }

    #[test]
    fn order_book_policy_lines_are_readable_and_gui_safe() {
        let stats = moo::OrderBookPolicyStats::new(7, 8, 9, 10, 11, 12);
        let lines = order_book_policy_lines(&stats);
        assert_eq!(lines[0], "order_book_policy_active_leases=7");
        assert_eq!(lines[1], "order_book_policy_active_symbols=8");
        assert_eq!(lines[2], "order_book_policy_subscribed_symbols=9");
        assert_eq!(lines[3], "order_book_policy_pending_unsubscribes=10");
        assert_eq!(lines[4], "order_book_policy_subscribe_failures=11");
        assert_eq!(lines[5], "order_book_policy_unsubscribe_failures=12");
    }

    #[test]
    fn ticker_policy_lines_are_readable_and_gui_safe() {
        let stats = moo::TickerPolicyStats::new(13, 14, 15, 16, 17, 18);
        let lines = ticker_policy_lines(&stats);
        assert_eq!(lines[0], "ticker_policy_active_leases=13");
        assert_eq!(lines[1], "ticker_policy_active_symbols=14");
        assert_eq!(lines[2], "ticker_policy_subscribed_symbols=15");
        assert_eq!(lines[3], "ticker_policy_pending_unsubscribes=16");
        assert_eq!(lines[4], "ticker_policy_subscribe_failures=17");
        assert_eq!(lines[5], "ticker_policy_unsubscribe_failures=18");
    }

    #[test]
    fn kline_policy_lines_are_readable_and_gui_safe() {
        let stats = moo::KlinePolicyStats::new(19, 20, 21, 22, 23, 24, 25);
        let lines = kline_policy_lines(&stats);
        assert_eq!(lines[0], "kline_policy_active_leases=19");
        assert_eq!(lines[1], "kline_policy_active_symbols=20");
        assert_eq!(lines[2], "kline_policy_active_symbol_periods=21");
        assert_eq!(lines[3], "kline_policy_subscribed_count=22");
        assert_eq!(lines[4], "kline_policy_pending_unsubscribes=23");
        assert_eq!(lines[5], "kline_policy_subscribe_failures=24");
        assert_eq!(lines[6], "kline_policy_unsubscribe_failures=25");
    }

    #[test]
    fn timeline_policy_lines_are_readable_and_gui_safe() {
        let stats = moo::TimelinePolicyStats::new(35, 36, 37, 38, 39, 40);
        let lines = timeline_policy_lines(&stats);
        assert_eq!(lines[0], "timeline_policy_active_leases=35");
        assert_eq!(lines[1], "timeline_policy_active_symbols=36");
        assert_eq!(lines[2], "timeline_policy_subscribed_symbols=37");
        assert_eq!(lines[3], "timeline_policy_pending_unsubscribes=38");
        assert_eq!(lines[4], "timeline_policy_subscribe_failures=39");
        assert_eq!(lines[5], "timeline_policy_unsubscribe_failures=40");
    }
}
