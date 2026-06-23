// Phase 026: GUI Refresh Loop and Feed Intent Bootstrap
//
// This is the GUI-facing entry point for the moo application.
// It communicates only with the daemon through IPC.
// It does NOT access OpenD directly.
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
    ipc::{
        read_framed_message, write_framed_message, IpcCodec, JsonIpcCodec, DEFAULT_MAX_FRAME_LEN,
    },
    IpcMessage, IpcRequest, IpcResponse, KlinePeriod, Market, MarketDataFeed, Security,
};
use tokio::net::UnixStream;

// ---------------------------------------------------------------------------
// Refresh configuration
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

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------

#[tokio::main]
async fn main() {
    if let Err(err) = run().await {
        eprintln!("moo-gui bootstrap failed: {err}");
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
        }
        other => return Err(format!("unexpected status response: {other:?}").into()),
    }

    // 2. GetWatchlistView — retrieve current daemon watchlist projection
    let watchlist = send_recv(
        &config.socket_path,
        &codec,
        IpcRequest::GetWatchlistView {
            request_id: Some(2),
        },
    )
    .await?;
    let watchlist_view = match &watchlist {
        IpcResponse::WatchlistView { view, .. } => {
            println!("watchlist_source={:?}", view.source);
            println!("watchlist_groups={}", view.groups.len());
            view
        }
        other => return Err(format!("unexpected watchlist response: {other:?}").into()),
    };

    // 3. Select symbol
    let symbol = select_symbol(watchlist_view);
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
// Helpers
// ---------------------------------------------------------------------------

fn format_symbol(symbol: &Security) -> String {
    let market_str = match &symbol.market {
        Market::Us => "US",
        Market::Hk => "HK",
        Market::Cn => "CN",
        Market::Unknown(s) => s.as_str(),
    };
    format!("{market_str}.{}", symbol.code)
}

/// Select the first symbol from the first non-empty watchlist group.
///
/// Selection rule:
/// - If `GetWatchlistView` returns at least one symbol, select the first symbol
///   from the first non-empty group.
/// - If the watchlist is empty, fall back to `US.AAPL` for `GetSymbolView`
///   boundary validation.
fn select_symbol(watchlist_view: &moo::WatchlistView) -> Security {
    for group in &watchlist_view.groups {
        if !group.symbols.is_empty() {
            return group.symbols[0].symbol.clone();
        }
    }
    Security {
        market: Market::Us,
        code: "AAPL".to_string(),
    }
}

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
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use moo::{
        FeedDataStatus, SymbolDisplay, WatchlistGroupType, WatchlistGroupView, WatchlistLoadStatus,
        WatchlistSource, WatchlistSymbolView,
    };

    fn us_aapl() -> Security {
        Security {
            market: Market::Us,
            code: "AAPL".to_string(),
        }
    }

    fn us_nvda() -> Security {
        Security {
            market: Market::Us,
            code: "NVDA".to_string(),
        }
    }

    fn make_watchlist_view(groups: Vec<WatchlistGroupView>) -> moo::WatchlistView {
        let count: usize = groups.iter().map(|g| g.symbols.len()).sum();
        moo::WatchlistView {
            source: WatchlistSource::CustomGroupsOnly,
            load_status: WatchlistLoadStatus::Complete,
            groups,
            total_symbols: count,
            subscribed_count: 0,
            warnings: vec![],
        }
    }

    fn symbol_view(sym: Security) -> WatchlistSymbolView {
        let label = match &sym.market {
            Market::Us => format!("US.{}", sym.code),
            Market::Hk => format!("HK.{}", sym.code),
            Market::Cn => format!("CN.{}", sym.code),
            Market::Unknown(s) => format!("{}.{}", s, sym.code),
        };
        WatchlistSymbolView {
            display: SymbolDisplay {
                market: format!("{:?}", sym.market),
                code: sym.code.clone(),
                name: None,
                label,
            },
            subscribed: false,
            quote_status: FeedDataStatus::NotRequested,
            freshness: None,
            symbol: sym,
        }
    }

    // --- Symbol selection tests (Phase 025, preserved) ---

    #[test]
    fn select_symbol_returns_first_from_first_non_empty_group() {
        let view = make_watchlist_view(vec![
            WatchlistGroupView {
                name: "EmptyGroup".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
            WatchlistGroupView {
                name: "TechGroup".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![symbol_view(us_aapl()), symbol_view(us_nvda())],
                symbol_count: 2,
            },
        ]);
        assert_eq!(select_symbol(&view), us_aapl());
    }

    #[test]
    fn select_symbol_skips_empty_groups() {
        let view = make_watchlist_view(vec![
            WatchlistGroupView {
                name: "Empty".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
            WatchlistGroupView {
                name: "Stocks".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![symbol_view(us_nvda())],
                symbol_count: 1,
            },
        ]);
        assert_eq!(select_symbol(&view), us_nvda());
    }

    #[test]
    fn select_symbol_falls_back_when_watchlist_empty() {
        let view = make_watchlist_view(vec![]);
        assert_eq!(select_symbol(&view), us_aapl());
    }

    #[test]
    fn select_symbol_falls_back_when_all_groups_empty() {
        let view = make_watchlist_view(vec![
            WatchlistGroupView {
                name: "Empty1".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
            WatchlistGroupView {
                name: "Empty2".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
        ]);
        assert_eq!(select_symbol(&view), us_aapl());
    }

    // --- Clamping tests (pure functions, no env needed) ---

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
}
