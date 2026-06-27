use std::{
    collections::{HashMap, HashSet},
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::Arc,
    time::{Duration, SystemTime},
};

use tokio::{
    sync::{mpsc, Mutex},
    task::JoinHandle,
    time::Instant,
};

use crate::{
    api::{
        BasicQuote, BasicQuoteStream, CandlesView, CustomGroupMutationResult, CustomGroupSetResult,
        GetBasicQuoteResult, GetCandlesResult, GetMarketSnapshotResult, GetOrderBookResult,
        GetSnapshotResult, GetTickerResult, GetTimelineResult, KlinePeriod, MarketDataFeed,
        MarketSnapshotQuote, MooClient, OrderBookSnapshot, OrderBookView, Security, SubType,
        SymbolView, TickerView, TimelineView, WatchlistGroup, WatchlistGroupTypeFilter,
        WatchlistItem, WatchlistModifyOp, WatchlistSnapshot, WatchlistView,
    },
    daemon::{
        fanout::{run_push_router, spawn_feed_listener, FanoutState},
        feed_lease::{BasicQuoteFeedPolicyState, FeedLeaseOwner, FeedLeaseTable},
        persistence,
        snapshot_cache::SnapshotCache,
        snapshot_query::{fetch_misses, split_cache_hits},
        stats::DaemonStats,
        subscription_table::{
            PersistedSubscription, SubscriberId, SubscriptionKey, SubscriptionTable,
        },
        view::{
            basic_quote_requested, candles_view, is_basic_subscribed, order_book_requested,
            order_book_view, symbol_view, ticker_requested, ticker_view, timeline_view,
            watchlist_view_from_snapshot,
        },
        watchlist::{
            add_symbols_to_custom_group, build_watchlist_snapshot, get_custom_group_symbols,
            list_custom_groups, modify_watchlist, remove_symbols_from_custom_group,
            set_custom_group_symbols_without_validation, CustomGroupCache,
        },
        BasicQuotePolicyStats, BootstrapSource, KlinePolicyStats, OrderBookPolicyStats,
        TickerPolicyStats, TimelinePolicyStats, WatchlistBootstrapMode, WatchlistGroupSelection,
    },
    IpcEvent, MooError,
};

use crate::opend::{
    QOT_UPDATE_KL_PROTO_ID, QOT_UPDATE_ORDER_BOOK_PROTO_ID, QOT_UPDATE_RT_PROTO_ID,
    QOT_UPDATE_TICKER_PROTO_ID,
};

#[derive(Debug, Clone)]
pub enum DaemonEvent {
    BasicQuote(BasicQuote),
}

pub struct SubscriptionLease {
    pub subscriber_id: SubscriberId,
    pub receiver: mpsc::Receiver<DaemonEvent>,
    pub initial_snapshot: Option<BasicQuote>,
}

pub trait DaemonWatchlistClient: Send + Sync {
    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>>;

    fn get_user_security_groups_by_type<'a>(
        &'a self,
        group_type: WatchlistGroupTypeFilter,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>>;

    fn get_user_securities<'a>(
        &'a self,
        group_name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>>;

    fn modify_user_security<'a>(
        &'a self,
        group_name: &'a str,
        op: WatchlistModifyOp,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>>;
}

pub trait DaemonQuoteClient: DaemonWatchlistClient + Send + Sync {
    fn subscribe_push_stream(&self) -> BasicQuoteStream;

    fn subscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>>;

    fn unsubscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>>;

    fn get_basic_quote<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetBasicQuoteResult>, MooError>> + Send + 'a>>;

    fn get_market_snapshot<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetMarketSnapshotResult>, MooError>> + Send + 'a>>;

    fn get_order_book<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetOrderBookResult>, MooError>> + Send + 'a>>;

    fn get_ticker<'a>(
        &'a self,
        security: Security,
        limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetTickerResult, MooError>> + Send + 'a>>;

    fn get_candles<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetCandlesResult, MooError>> + Send + 'a>>;

    fn request_history_kline<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        begin_time: &'a str,
        end_time: &'a str,
        max_count: i32,
    ) -> Pin<
        Box<
            dyn Future<
                    Output = Result<
                        crate::opend::request_history_kline::GetHistoryKlineResult,
                        MooError,
                    >,
                > + Send
                + 'a,
        >,
    >;

    fn get_market_state<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<crate::MarketState>, MooError>> + Send + 'a>>;

    fn get_timeline<'a>(
        &'a self,
        security: Security,
    ) -> Pin<Box<dyn Future<Output = Result<GetTimelineResult, MooError>> + Send + 'a>>;
}

impl DaemonWatchlistClient for MooClient {
    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_user_security_groups(self))
    }

    fn get_user_security_groups_by_type<'a>(
        &'a self,
        group_type: WatchlistGroupTypeFilter,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_user_security_groups_by_type(
            self, group_type,
        ))
    }

    fn get_user_securities<'a>(
        &'a self,
        group_name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_user_securities(self, group_name))
    }

    fn modify_user_security<'a>(
        &'a self,
        group_name: &'a str,
        op: WatchlistModifyOp,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(MooClient::modify_user_security(
            self, group_name, op, securities,
        ))
    }
}

impl DaemonQuoteClient for MooClient {
    fn subscribe_push_stream(&self) -> BasicQuoteStream {
        MooClient::subscribe_push_stream(self)
    }

    fn subscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(MooClient::subscribe(self, securities, sub_types))
    }

    fn unsubscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(MooClient::unsubscribe(self, securities, sub_types))
    }

    fn get_basic_quote<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetBasicQuoteResult>, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_basic_quote(self, securities))
    }

    fn get_market_snapshot<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetMarketSnapshotResult>, MooError>> + Send + 'a>>
    {
        Box::pin(MooClient::get_market_snapshot(self, securities))
    }

    fn get_order_book<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetOrderBookResult>, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_order_book(self, securities))
    }

    fn get_ticker<'a>(
        &'a self,
        security: Security,
        limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetTickerResult, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_ticker(self, security, limit))
    }

    fn get_candles<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetCandlesResult, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_candles(self, security, period, limit))
    }

    fn request_history_kline<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        begin_time: &'a str,
        end_time: &'a str,
        max_count: i32,
    ) -> Pin<
        Box<
            dyn Future<
                    Output = Result<
                        crate::opend::request_history_kline::GetHistoryKlineResult,
                        MooError,
                    >,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(MooClient::request_history_kline(
            self, security, period, begin_time, end_time, max_count,
        ))
    }

    fn get_timeline<'a>(
        &'a self,
        security: Security,
    ) -> Pin<Box<dyn Future<Output = Result<GetTimelineResult, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_timeline(self, security))
    }

    fn get_market_state<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<crate::MarketState>, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_market_state(self, securities))
    }
}

// ---------------------------------------------------------------------------
// Startup feed acquisition result types
// ---------------------------------------------------------------------------

/// Action taken for a symbol during startup feed acquisition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StartupFeedAction {
    SubscribeBasic,
    /// Symbol was skipped because OpenD/fallback classified market as closed.
    SkipClosed,
    /// Symbol was skipped because OpenD/fallback could not determine market state.
    SkipUnknown,
    /// Symbol was skipped — generic alias for auto-subscribe skip.
    SkipAutoSubscribe,
}

/// Decision for a single symbol during startup feed acquisition.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StartupFeedDecision {
    pub security: crate::Security,
    pub state: crate::daemon::runtime_policy::MarketSessionState,
    pub source: crate::daemon::runtime_policy::MarketSessionDecisionSource,
    pub action: StartupFeedAction,
    pub reason: String,
    /// Raw OpenD market-state value, if available from OpenD response.
    pub raw_state: Option<i32>,
}

/// Structured result of a startup feed acquisition run.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StartupFeedAcquisitionResult {
    pub total_candidates: usize,
    pub watchlist_candidates: usize,
    pub restored_candidates: usize,
    pub open: usize,
    pub closed: usize,
    pub unknown: usize,
    pub fallback: usize,
    pub subscribed: usize,
    pub skipped: usize,
    pub decisions: Vec<StartupFeedDecision>,
}

/// Identifies the origin of a startup feed acquisition failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StartupFeedFailureKind {
    /// Real acquisition error from OpenD or daemon service.
    RuntimeError,
    /// Diagnostic forced failure (e.g. MOO_STARTUP_FEED_FORCE_FAIL).
    DiagnosticForceFail,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StartupFeedFailure {
    pub kind: StartupFeedFailureKind,
    pub message: String,
    pub previous_result_present: bool,
    pub failed_at_unix_ms: Option<i64>,
}

/// Identifies the origin/ownership of a subscription feed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum FeedOwnership {
    /// Feed acquired during startup auto-subscribe.
    StartupAuto,
    /// Feed acquired during runtime RefreshWatchlist.
    RuntimeRefreshAuto,
    /// Feed acquired by explicit IPC client action (SubscribeEvents, EnsureSymbolFeeds).
    Manual,
    /// Feed candidate loaded from persisted subscription intent.
    PersistedIntent,
}

/// Diff of a runtime watchlist refresh: before vs after candidate universe.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RefreshWatchlistDiff {
    /// Symbols in new universe but not in previous.
    pub added: Vec<crate::Security>,
    /// Symbols in previous universe but not in new.
    pub removed: Vec<crate::Security>,
    /// Symbols present in both universes.
    pub unchanged: Vec<crate::Security>,
    /// Symbols removed from universe but retained due to manual subscription.
    pub retained_by_manual: Vec<crate::Security>,
    /// Symbols removed from universe but retained due to persisted intent.
    pub retained_by_persisted: Vec<crate::Security>,
    /// Symbols removed from universe with no manual/persisted retention.
    /// Eligible for eventual release via delayed unsubscribe.
    pub eligible_for_auto_release: Vec<crate::Security>,
    /// Auto-release was requested for these symbols via delayed unsubscribe.
    pub auto_release_requested: Vec<crate::Security>,
    /// Eligible symbols where auto-release was skipped (with reason stored elsewhere).
    pub auto_release_skipped: Vec<crate::Security>,
}

/// Combined result of a runtime watchlist refresh: gating decisions + diff.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RefreshWatchlistResult {
    /// Market-state gating result.
    pub gating: StartupFeedAcquisitionResult,
    /// Refresh diff.
    pub diff: RefreshWatchlistDiff,
}

/// Compute the diff between two candidate universes using feed ownership labels.
/// This is a standalone function to enable direct unit testing of diff classification.
pub fn compute_refresh_diff(
    previous_universe: &std::collections::HashSet<crate::Security>,
    new_universe: &std::collections::HashSet<crate::Security>,
    feed_owners: &std::collections::HashMap<
        crate::Security,
        std::collections::HashSet<FeedOwnership>,
    >,
) -> RefreshWatchlistDiff {
    let added: Vec<crate::Security> = new_universe
        .difference(previous_universe)
        .cloned()
        .collect();
    let removed: Vec<crate::Security> = previous_universe
        .difference(new_universe)
        .cloned()
        .collect();
    let unchanged: Vec<crate::Security> = new_universe
        .intersection(previous_universe)
        .cloned()
        .collect();

    use crate::daemon::service::FeedOwnership;
    let mut retained_by_manual: Vec<crate::Security> = Vec::new();
    let mut retained_by_persisted: Vec<crate::Security> = Vec::new();
    let mut eligible_for_auto_release: Vec<crate::Security> = Vec::new();

    for sym in &removed {
        let owners = feed_owners.get(sym).cloned().unwrap_or_default();
        if owners.contains(&FeedOwnership::Manual) {
            retained_by_manual.push(sym.clone());
        } else if owners.contains(&FeedOwnership::PersistedIntent) {
            retained_by_persisted.push(sym.clone());
        } else if owners.contains(&FeedOwnership::StartupAuto)
            || owners.contains(&FeedOwnership::RuntimeRefreshAuto)
        {
            eligible_for_auto_release.push(sym.clone());
        } else {
            // No known owner — safe default: eligible for release
            eligible_for_auto_release.push(sym.clone());
        }
    }

    RefreshWatchlistDiff {
        added,
        removed,
        unchanged,
        retained_by_manual,
        retained_by_persisted,
        eligible_for_auto_release,
        auto_release_requested: Vec::new(),
        auto_release_skipped: Vec::new(),
    }
}

/// Runtime watchlist refresh status: explicit state for IPC observability.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RefreshStatus {
    NotRun,
    Success(RefreshWatchlistResult),
    Failed(StartupFeedFailure),
}

/// Startup feed acquisition status: explicit state for IPC observability.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StartupFeedStatus {
    NotRun,
    Success(StartupFeedAcquisitionResult),
    Failed(StartupFeedFailure),
}

pub struct DaemonService {
    client: Arc<dyn DaemonQuoteClient>,
    inner: Arc<Mutex<Inner>>,
    min_subscription_duration: Duration,
    persistence_path: PathBuf,
    basic_quote_unsub_delay: Duration,
    order_book_unsub_delay: Duration,
    ticker_unsub_delay: Duration,
    timeline_unsub_delay: Duration,
    kline_unsub_delay: Duration,
}

impl Default for Inner {
    fn default() -> Self {
        let (event_tx, _) = tokio::sync::broadcast::channel(256);
        Self {
            event_broadcast: event_tx,
            table: SubscriptionTable::default(),
            snapshots: SnapshotCache::default(),
            subscriber_senders: HashMap::new(),
            restored_subscriptions: HashSet::new(),
            subscribed_at: HashMap::new(),
            pending_unsubscribes: HashMap::new(),
            push_router_started: false,
            next_subscriber_id: 0,
            stats: DaemonStats::default(),
            watchlist_snapshot: WatchlistSnapshot::default(),
            enable_watchlist_write: false,
            watchlist_groups: WatchlistGroupSelection::All,
            watchlist_max_groups: 10,
            watchlist_bootstrap_mode: WatchlistBootstrapMode::CustomGroupsOnly,
            custom_group_cache: None,
            custom_group_cache_ttl: Duration::from_millis(30_000),
            feed_leases: FeedLeaseTable::default(),
            order_books: HashMap::new(),
            ticker_cache: HashMap::new(),
            candles_cache: HashMap::new(),
            timeline_cache: HashMap::new(),
            basic_quote_refresh_attempted: HashSet::new(),
            basic_quote_refresh_failed: HashSet::new(),
            basic_quote_partial_released: HashSet::new(),
            basic_quote_final_released: HashSet::new(),
            order_book_partial_released: HashSet::new(),
            order_book_final_released: HashSet::new(),
            basic_quote_opend_subscribed: HashSet::new(),
            basic_quote_pending_unsubscribes: HashMap::new(),
            basic_quote_subscribe_failed: HashSet::new(),
            basic_quote_unsubscribe_failed: HashSet::new(),
            order_book_opend_subscribed: HashSet::new(),
            order_book_pending_unsubscribes: HashMap::new(),
            order_book_subscribe_failed: HashSet::new(),
            order_book_unsubscribe_failed: HashSet::new(),
            ticker_partial_released: HashSet::new(),
            ticker_final_released: HashSet::new(),
            ticker_opend_subscribed: HashSet::new(),
            ticker_pending_unsubscribes: HashMap::new(),
            ticker_subscribe_failed: HashSet::new(),
            ticker_unsubscribe_failed: HashSet::new(),
            kline_opend_subscribed: HashSet::new(),
            kline_pending_unsubscribes: HashMap::new(),
            kline_subscribe_failed: HashSet::new(),
            kline_unsubscribe_failed: HashSet::new(),
            timeline_opend_subscribed: HashSet::new(),
            timeline_pending_unsubscribes: HashMap::new(),
            timeline_subscribe_failed: HashSet::new(),
            timeline_unsubscribe_failed: HashSet::new(),
            startup_feed_result: StartupFeedStatus::NotRun,
            last_refresh: RefreshStatus::NotRun,
            previous_refresh_universe: std::collections::HashSet::new(),
            diagnostics: crate::daemon::DaemonDiagnosticsStatus {
                startup_feed_force_fail: false,
            },
            feed_owners: std::collections::HashMap::new(),
        }
    }
}

struct Inner {
    table: SubscriptionTable,
    snapshots: SnapshotCache,
    subscriber_senders: HashMap<SubscriberId, mpsc::Sender<DaemonEvent>>,
    event_broadcast: tokio::sync::broadcast::Sender<IpcEvent>,
    restored_subscriptions: HashSet<SubscriptionKey>,
    subscribed_at: HashMap<SubscriptionKey, Instant>,
    pending_unsubscribes: HashMap<SubscriptionKey, JoinHandle<()>>,
    push_router_started: bool,
    next_subscriber_id: u64,
    stats: DaemonStats,
    watchlist_snapshot: WatchlistSnapshot,
    enable_watchlist_write: bool,
    watchlist_groups: WatchlistGroupSelection,
    watchlist_max_groups: usize,
    watchlist_bootstrap_mode: WatchlistBootstrapMode,
    custom_group_cache: Option<CustomGroupCache>,
    custom_group_cache_ttl: Duration,
    feed_leases: FeedLeaseTable,
    order_books: HashMap<Security, OrderBookSnapshot>,
    ticker_cache: HashMap<Security, GetTickerResult>,
    candles_cache: HashMap<(Security, KlinePeriod), GetCandlesResult>,
    timeline_cache: HashMap<Security, GetTimelineResult>,
    basic_quote_refresh_attempted: HashSet<Security>,
    basic_quote_refresh_failed: HashSet<Security>,
    basic_quote_partial_released: HashSet<Security>,
    basic_quote_final_released: HashSet<Security>,
    order_book_partial_released: HashSet<Security>,
    order_book_final_released: HashSet<Security>,
    basic_quote_opend_subscribed: HashSet<Security>,
    basic_quote_pending_unsubscribes: HashMap<Security, Instant>,
    basic_quote_subscribe_failed: HashSet<Security>,
    basic_quote_unsubscribe_failed: HashSet<Security>,
    order_book_opend_subscribed: HashSet<Security>,
    order_book_pending_unsubscribes: HashMap<Security, Instant>,
    order_book_subscribe_failed: HashSet<Security>,
    order_book_unsubscribe_failed: HashSet<Security>,
    ticker_partial_released: HashSet<Security>,
    ticker_final_released: HashSet<Security>,
    ticker_opend_subscribed: HashSet<Security>,
    ticker_pending_unsubscribes: HashMap<Security, Instant>,
    ticker_subscribe_failed: HashSet<Security>,
    ticker_unsubscribe_failed: HashSet<Security>,
    kline_opend_subscribed: HashSet<(Security, KlinePeriod)>,
    kline_pending_unsubscribes: HashMap<(Security, KlinePeriod), Instant>,
    kline_subscribe_failed: HashSet<(Security, KlinePeriod)>,
    kline_unsubscribe_failed: HashSet<(Security, KlinePeriod)>,
    timeline_opend_subscribed: HashSet<Security>,
    timeline_pending_unsubscribes: HashMap<Security, Instant>,
    timeline_subscribe_failed: HashSet<Security>,
    timeline_unsubscribe_failed: HashSet<Security>,
    /// Result of the most recent startup feed acquisition.
    startup_feed_result: StartupFeedStatus,
    /// Result of the most recent runtime watchlist refresh.
    last_refresh: RefreshStatus,
    /// Candidate universe from the previous runtime refresh (for diff computation).
    previous_refresh_universe: std::collections::HashSet<crate::Security>,
    /// Diagnostic override flags for operational safety visibility.
    diagnostics: crate::daemon::DaemonDiagnosticsStatus,
    /// Per-security feed ownership labels.
    feed_owners: std::collections::HashMap<
        crate::Security,
        std::collections::HashSet<crate::daemon::service::FeedOwnership>,
    >,
}

fn market_data_quote_display(quote: &crate::BasicQuote) -> Option<crate::MarketDataQuoteDisplay> {
    let last = display_f64(quote.cur_price);
    let change = display_f64(quote.cur_price - quote.last_close_price);
    let change_rate = if quote.last_close_price == 0.0 {
        None
    } else {
        display_f64((quote.cur_price - quote.last_close_price) / quote.last_close_price * 100.0)
    };

    if last.is_none() && change.is_none() && change_rate.is_none() {
        None
    } else {
        Some(crate::MarketDataQuoteDisplay {
            last,
            change,
            change_rate,
        })
    }
}

fn market_snapshot_quote_display(
    quote: &MarketSnapshotQuote,
) -> Option<crate::MarketDataQuoteDisplay> {
    let last_price = quote
        .last_price
        .filter(|value| value.is_finite() && *value > 0.0)?;
    let (change, change_rate) = match quote
        .prev_close_price
        .filter(|value| value.is_finite() && *value > 0.0)
    {
        Some(prev_close) => {
            let change_value = last_price - prev_close;
            (
                display_f64(change_value),
                display_f64(change_value / prev_close * 100.0),
            )
        }
        None => (None, None),
    };

    Some(crate::MarketDataQuoteDisplay {
        last: display_f64(last_price),
        change,
        change_rate,
    })
}

fn market_snapshot_is_usable(quote: &MarketSnapshotQuote) -> bool {
    quote
        .last_price
        .filter(|value| value.is_finite() && *value > 0.0)
        .is_some()
}

fn display_f64(value: f64) -> Option<String> {
    if value.is_finite() {
        Some(format!("{value:.6}"))
    } else {
        None
    }
}

fn parse_display_f64(value: &str) -> Option<f64> {
    value.parse::<f64>().ok().filter(|v| v.is_finite())
}

#[derive(Debug, Clone)]
struct PreviousTradingDayFallbackSelection {
    selected: crate::CandleView,
    previous: Option<crate::CandleView>,
    latest_allowed_date: String,
}

fn previous_trading_day_quote_display(
    selected: &crate::CandleView,
    previous: Option<&crate::CandleView>,
) -> Option<crate::MarketDataQuoteDisplay> {
    let latest_close = parse_display_f64(&selected.close)?;
    let previous_close = previous.and_then(|candle| parse_display_f64(&candle.close));

    let (change, change_rate) = if let Some(prev_close) = previous_close {
        let change_value = latest_close - prev_close;
        let rate = if prev_close == 0.0 {
            None
        } else {
            display_f64(change_value / prev_close * 100.0)
        };
        (display_f64(change_value), rate)
    } else {
        (None, None)
    };

    Some(crate::MarketDataQuoteDisplay {
        last: display_f64(latest_close),
        change,
        change_rate,
    })
}

fn select_previous_trading_day_fallback_bar(
    daily_candles: &[crate::CandleView],
    now_secs: u64,
) -> Result<PreviousTradingDayFallbackSelection, String> {
    if daily_candles.is_empty() {
        return Err(
            "no_history_data previous trading day fallback: no daily history data".to_string(),
        );
    }

    let latest_allowed_date = latest_completed_us_daily_bar_date(now_secs);
    let mut parsed = Vec::with_capacity(daily_candles.len());
    for candle in daily_candles {
        let date = parse_daily_bar_date(&candle.time).ok_or_else(|| {
            format!(
                "fallback_date_unverified: unable to parse daily bar time '{}'",
                candle.time
            )
        })?;
        parsed.push((date, candle.clone()));
    }

    parsed.sort_by(|(left_date, _), (right_date, _)| left_date.cmp(right_date));
    let eligible = parsed
        .into_iter()
        .filter(|(date, _)| date <= &latest_allowed_date)
        .collect::<Vec<_>>();

    if eligible.is_empty() {
        return Err(format!(
            "no completed daily history bar at or before {latest_allowed_date}"
        ));
    }

    let selected = eligible.last().map(|(_, candle)| candle.clone()).unwrap();
    let previous = eligible
        .iter()
        .rev()
        .nth(1)
        .map(|(_, candle)| candle.clone());

    Ok(PreviousTradingDayFallbackSelection {
        selected,
        previous,
        latest_allowed_date,
    })
}

fn parse_daily_bar_date(time: &str) -> Option<String> {
    let date = time.get(0..10)?;
    let bytes = date.as_bytes();
    if bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        Some(date.to_string())
    } else {
        None
    }
}

fn latest_completed_us_daily_bar_date(now_secs: u64) -> String {
    let et_secs = crate::daemon::runtime_policy::utc_to_et_timestamp(now_secs);
    let et_days = (et_secs / 86_400) as i64;
    let dow = ((et_days + 4) % 7) as u32;
    let tod = et_secs % 86_400;
    let close_secs = 16 * 3_600;

    let selected_days = if dow == 0 {
        et_days - 2
    } else if dow == 6 {
        et_days - 1
    } else if tod >= close_secs {
        et_days
    } else {
        previous_weekday_days(et_days)
    };
    let (y, m, d) = crate::daemon::runtime_policy::unix_epoch_days_to_date(selected_days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn previous_weekday_days(mut days: i64) -> i64 {
    for _ in 0..7 {
        days -= 1;
        let dow = ((days + 4) % 7) as u32;
        if dow != 0 && dow != 6 {
            return days;
        }
    }
    days
}

fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl DaemonService {
    pub fn new(client: Arc<MooClient>, persistence_path: impl Into<PathBuf>) -> Self {
        Self::with_min_subscription_duration(client, persistence_path, Duration::from_secs(60))
    }

    pub fn with_min_subscription_duration(
        client: Arc<MooClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
    ) -> Self {
        Self::with_quote_client(client, persistence_path, min_subscription_duration)
    }

    pub fn with_quote_client(
        client: Arc<dyn DaemonQuoteClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
    ) -> Self {
        Self::with_quote_client_and_basic_quote_unsub_delay(
            client,
            persistence_path,
            min_subscription_duration,
            crate::daemon::DaemonRuntimeConfig::DEFAULT_BASIC_QUOTE_UNSUB_DELAY,
        )
    }

    pub fn with_quote_client_and_basic_quote_unsub_delay(
        client: Arc<dyn DaemonQuoteClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
        basic_quote_unsub_delay: Duration,
    ) -> Self {
        Self::with_quote_client_and_order_book_unsub_delay(
            client,
            persistence_path,
            min_subscription_duration,
            basic_quote_unsub_delay,
            crate::daemon::DaemonRuntimeConfig::DEFAULT_ORDER_BOOK_UNSUB_DELAY,
        )
    }

    pub fn with_quote_client_and_order_book_unsub_delay(
        client: Arc<dyn DaemonQuoteClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
        basic_quote_unsub_delay: Duration,
        order_book_unsub_delay: Duration,
    ) -> Self {
        Self::with_quote_client_and_ticker_unsub_delay(
            client,
            persistence_path,
            min_subscription_duration,
            basic_quote_unsub_delay,
            order_book_unsub_delay,
            crate::daemon::DaemonRuntimeConfig::DEFAULT_TICKER_UNSUB_DELAY,
        )
    }

    pub fn with_quote_client_and_ticker_unsub_delay(
        client: Arc<dyn DaemonQuoteClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
        basic_quote_unsub_delay: Duration,
        order_book_unsub_delay: Duration,
        ticker_unsub_delay: Duration,
    ) -> Self {
        Self::with_quote_client_and_kline_unsub_delay(
            client,
            persistence_path,
            min_subscription_duration,
            basic_quote_unsub_delay,
            order_book_unsub_delay,
            ticker_unsub_delay,
            crate::daemon::DaemonRuntimeConfig::DEFAULT_KLINE_UNSUB_DELAY,
        )
    }

    pub fn with_quote_client_and_kline_unsub_delay(
        client: Arc<dyn DaemonQuoteClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
        basic_quote_unsub_delay: Duration,
        order_book_unsub_delay: Duration,
        ticker_unsub_delay: Duration,
        kline_unsub_delay: Duration,
    ) -> Self {
        Self::with_quote_client_and_timeline_unsub_delay(
            client,
            persistence_path,
            min_subscription_duration,
            basic_quote_unsub_delay,
            order_book_unsub_delay,
            ticker_unsub_delay,
            kline_unsub_delay,
            crate::daemon::DaemonRuntimeConfig::DEFAULT_TIMELINE_UNSUB_DELAY,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_quote_client_and_timeline_unsub_delay(
        client: Arc<dyn DaemonQuoteClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
        basic_quote_unsub_delay: Duration,
        order_book_unsub_delay: Duration,
        ticker_unsub_delay: Duration,
        kline_unsub_delay: Duration,
        timeline_unsub_delay: Duration,
    ) -> Self {
        Self {
            client,
            inner: Arc::new(Mutex::new(Inner {
                watchlist_snapshot: WatchlistSnapshot::empty(),
                watchlist_max_groups: 10,
                watchlist_bootstrap_mode: WatchlistBootstrapMode::CustomGroupsOnly,
                custom_group_cache_ttl: Duration::from_millis(30_000),
                ..Inner::default()
            })),
            min_subscription_duration,
            persistence_path: persistence_path.into(),
            basic_quote_unsub_delay,
            order_book_unsub_delay,
            ticker_unsub_delay,
            kline_unsub_delay,
            timeline_unsub_delay,
        }
    }

    pub async fn set_watchlist_write_enabled(&self, enabled: bool) {
        self.inner.lock().await.enable_watchlist_write = enabled;
    }

    pub async fn configure_watchlist(
        &self,
        groups: WatchlistGroupSelection,
        max_groups: usize,
        write_enabled: bool,
        mode: WatchlistBootstrapMode,
        custom_group_cache_ttl_ms: u64,
    ) {
        let mut inner = self.inner.lock().await;
        inner.watchlist_groups = groups;
        inner.watchlist_max_groups = max_groups;
        inner.enable_watchlist_write = write_enabled;
        inner.watchlist_bootstrap_mode = mode;
        inner.custom_group_cache_ttl = Duration::from_millis(custom_group_cache_ttl_ms);
    }

    pub async fn invalidate_custom_group_cache(&self) {
        self.inner.lock().await.custom_group_cache = None;
    }

    /// Returns a copy of the cached group list if fresh, else fetches and caches.
    pub(crate) async fn list_custom_groups_cached(
        &self,
        force_refresh: bool,
    ) -> Result<Vec<WatchlistGroup>, MooError> {
        {
            let inner = self.inner.lock().await;
            if !force_refresh {
                if let Some(ref cache) = inner.custom_group_cache {
                    if cache.is_fresh(inner.custom_group_cache_ttl) {
                        return Ok(cache.groups().to_vec());
                    }
                }
            }
        }
        let groups = list_custom_groups(self.client.as_ref()).await?;
        let mut inner = self.inner.lock().await;
        inner.custom_group_cache = Some(CustomGroupCache::new(groups.clone()));
        Ok(groups)
    }

    /// Validates a custom group exists, using cache if possible.
    pub(crate) async fn validate_custom_group_cached(
        &self,
        group_name: &str,
        force_refresh: bool,
    ) -> Result<WatchlistGroup, MooError> {
        let groups = self.list_custom_groups_cached(force_refresh).await?;
        let group = groups
            .into_iter()
            .find(|g| g.name == group_name)
            .ok_or_else(|| {
                MooError::InvalidConfig(format!("Custom group '{group_name}' does not exist"))
            })?;
        Ok(group)
    }

    pub fn start_push_router(&self) {
        let client = Arc::clone(&self.client);
        let inner = Arc::clone(&self.inner);
        tokio::spawn(async move {
            {
                let mut inner = inner.lock().await;
                if inner.push_router_started {
                    tracing::debug!("daemon push router already started");
                    return;
                }
                inner.push_router_started = true;
            }
            let stream = client.subscribe_push_stream();
            // Spawn per-feed push listeners using the shared packet broadcast
            for (name, proto_id) in &[
                ("OrderBook", QOT_UPDATE_ORDER_BOOK_PROTO_ID),
                ("Ticker", QOT_UPDATE_TICKER_PROTO_ID),
                ("Kline", QOT_UPDATE_KL_PROTO_ID),
                ("Timeline", QOT_UPDATE_RT_PROTO_ID),
            ] {
                let rx = stream.subscribe_packets();
                let st = Arc::clone(&inner);
                spawn_feed_listener(rx, st, name, *proto_id);
            }
            run_push_router(stream, inner).await;
        });
    }

    pub async fn subscribe_basic(&self, security: Security) -> Result<SubscriptionLease, MooError> {
        self.subscribe(vec![(security, SubType::Basic)]).await
    }

    pub async fn subscribe(
        &self,
        interests: Vec<(Security, SubType)>,
    ) -> Result<SubscriptionLease, MooError> {
        let (tx, rx) = mpsc::channel(256);
        let subscriber_id = {
            let mut inner = self.inner.lock().await;
            inner.next_subscriber_id += 1;
            let subscriber_id = SubscriberId(inner.next_subscriber_id);
            inner.subscriber_senders.insert(subscriber_id, tx);
            subscriber_id
        };
        let snapshots = self
            .add_interest_pairs_for_subscriber(subscriber_id, interests)
            .await?;

        Ok(SubscriptionLease {
            subscriber_id,
            receiver: rx,
            initial_snapshot: snapshots.into_iter().next(),
        })
    }

    pub async fn add_interests_for_subscriber(
        &self,
        subscriber_id: SubscriberId,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Result<Vec<BasicQuote>, MooError> {
        let interests = securities
            .into_iter()
            .flat_map(|security| {
                sub_types
                    .iter()
                    .copied()
                    .map(move |sub_type| (security.clone(), sub_type))
            })
            .collect();
        self.add_interest_pairs_for_subscriber(subscriber_id, interests)
            .await
    }

    pub async fn add_interest_pairs_for_subscriber(
        &self,
        subscriber_id: SubscriberId,
        interests: Vec<(Security, SubType)>,
    ) -> Result<Vec<BasicQuote>, MooError> {
        let mut real_subs = Vec::new();
        let mut snapshots = Vec::new();
        {
            let mut inner = self.inner.lock().await;
            for (security, sub_type) in &interests {
                let key = SubscriptionKey::new(security.clone(), *sub_type);
                if let Some(handle) = inner.pending_unsubscribes.remove(&key) {
                    handle.abort();
                }
                let needs_real_sub =
                    inner
                        .table
                        .add_interest(subscriber_id, security.clone(), *sub_type)
                        && !inner.restored_subscriptions.contains(&key);
                if needs_real_sub {
                    real_subs.push((security.clone(), *sub_type));
                }
                if let Some(snapshot) = inner.snapshots.get(security).cloned() {
                    snapshots.push(snapshot);
                }
            }
        }

        for (security, sub_type) in &real_subs {
            self.client
                .subscribe(vec![security.clone()], vec![*sub_type])
                .await?;
            let mut inner = self.inner.lock().await;
            inner.subscribed_at.insert(
                SubscriptionKey::new(security.clone(), *sub_type),
                Instant::now(),
            );
            inner.stats.opend_subscribe_requests += 1;
            inner
                .feed_owners
                .entry(security.clone())
                .or_insert_with(std::collections::HashSet::new)
                .insert(FeedOwnership::Manual);
        }

        self.persist_current_subscriptions().await?;
        Ok(snapshots)
    }

    pub async fn bootstrap(
        &self,
        source: BootstrapSource,
        groups: &WatchlistGroupSelection,
        max_groups: usize,
        mode: WatchlistBootstrapMode,
    ) -> Result<(), MooError> {
        match source {
            BootstrapSource::Watchlist => self
                .refresh_watchlist_and_subscribe(groups, max_groups, mode)
                .await
                .map(|_| ()),
            BootstrapSource::State | BootstrapSource::None => Ok(()),
        }
    }

    /// Runtime market-state-gated watchlist refresh.
    /// Refreshes watchlist from OpenD, builds candidate universe, queries
    /// Qot_GetMarketState = 3223, and subscribes only Open symbols.
    /// Returns structured result and stores it in status as last_refresh.
    pub async fn refresh_watchlist_runtime(
        &self,
    ) -> Result<crate::daemon::service::RefreshWatchlistResult, MooError> {
        // Step 1: Refresh watchlist from OpenD
        let (groups, max_groups, mode) = {
            let inner = self.inner.lock().await;
            (
                inner.watchlist_groups.clone(),
                inner.watchlist_max_groups,
                inner.watchlist_bootstrap_mode.clone(),
            )
        };
        let snapshot =
            build_watchlist_snapshot(self.client.as_ref(), &groups, max_groups, mode).await?;
        self.inner.lock().await.watchlist_snapshot = snapshot.clone();

        // Step 2: Build candidate universe from refreshed watchlist + persisted intent
        let mut symbols: Vec<crate::Security> = snapshot
            .items
            .iter()
            .map(|item| item.security.clone())
            .collect();
        let watchlist_candidates = symbols.len();

        // Merge persisted subscription intent from in-memory state
        let extra_candidates: Vec<crate::Security> = {
            let inner = self.inner.lock().await;
            inner
                .restored_subscriptions
                .iter()
                .map(|key| key.security.clone())
                .collect()
        };
        let existing: std::collections::HashSet<crate::Security> =
            symbols.iter().cloned().collect();
        for sym in &extra_candidates {
            if !existing.contains(sym) {
                symbols.push(sym.clone());
            }
        }
        let restored_candidates = extra_candidates.len();

        if symbols.is_empty() {
            let gating = StartupFeedAcquisitionResult {
                total_candidates: 0,
                watchlist_candidates,
                restored_candidates,
                open: 0,
                closed: 0,
                unknown: 0,
                fallback: 0,
                subscribed: 0,
                skipped: 0,
                decisions: Vec::new(),
            };
            let previous_universe = {
                let mut inner = self.inner.lock().await;
                std::mem::take(&mut inner.previous_refresh_universe)
            };
            let feed_owners = {
                let inner = self.inner.lock().await;
                inner.feed_owners.clone()
            };
            let new_universe = std::collections::HashSet::new();
            let diff = compute_refresh_diff(&previous_universe, &new_universe, &feed_owners);

            // Auto-release eligible symbols from previous universe
            let mut auto_release_requested: Vec<crate::Security> = Vec::new();
            let mut auto_release_skipped: Vec<crate::Security> = Vec::new();
            for sym in &diff.eligible_for_auto_release {
                let in_manual = diff.retained_by_manual.contains(sym);
                let in_persisted = diff.retained_by_persisted.contains(sym);
                if in_manual || in_persisted {
                    auto_release_skipped.push(sym.clone());
                    continue;
                }
                let key_basic = crate::daemon::subscription_table::SubscriptionKey::new(
                    sym.clone(),
                    crate::SubType::Basic,
                );
                {
                    let mut inner = self.inner.lock().await;
                    inner.restored_subscriptions.remove(&key_basic);
                    if let std::collections::hash_map::Entry::Occupied(mut entry) =
                        inner.feed_owners.entry(sym.clone())
                    {
                        entry.get_mut().remove(&FeedOwnership::StartupAuto);
                        entry.get_mut().remove(&FeedOwnership::RuntimeRefreshAuto);
                        if entry.get().is_empty() {
                            entry.remove();
                        }
                    }
                }
                self.schedule_or_run_unsubscribe(key_basic).await;
                auto_release_requested.push(sym.clone());
            }

            let mut diff = diff;
            diff.auto_release_requested = auto_release_requested;
            diff.auto_release_skipped = auto_release_skipped;

            let wr = crate::daemon::service::RefreshWatchlistResult { gating, diff };
            self.inner.lock().await.last_refresh = RefreshStatus::Success(wr.clone());
            return Ok(wr);
        }

        // Step 3: Market-state gating
        let provider = crate::daemon::runtime_policy::OpenDMarketSessionProvider::new(
            self.client.clone(),
            crate::daemon::runtime_policy::MarketSessionPolicy::default(),
        );
        let provider_decisions = provider.decide_for_symbols(&symbols).await;

        use crate::daemon::runtime_policy::{MarketSessionDecisionSource, MarketSessionState};

        let mut open_count = 0u64;
        let mut closed_count = 0u64;
        let mut unknown_count = 0u64;
        let mut fallback_count = 0u64;
        let mut result_decisions = Vec::new();

        for (sym, dec) in symbols.iter().zip(provider_decisions.iter()) {
            let action: StartupFeedAction;
            match dec.decision.state {
                MarketSessionState::Open => {
                    if dec.source == MarketSessionDecisionSource::PolicyFallback {
                        fallback_count += 1;
                    }
                    open_count += 1;
                    action = StartupFeedAction::SubscribeBasic;
                    self.restore_global_subscriptions(vec![(sym.clone(), crate::SubType::Basic)])
                        .await?;
                    self.add_feed_owner(sym, FeedOwnership::StartupAuto).await;
                }
                MarketSessionState::Closed => {
                    closed_count += 1;
                    action = StartupFeedAction::SkipAutoSubscribe;
                }
                MarketSessionState::Unknown => {
                    unknown_count += 1;
                    action = StartupFeedAction::SkipAutoSubscribe;
                }
            }
            result_decisions.push(StartupFeedDecision {
                security: sym.clone(),
                state: dec.decision.state,
                source: dec.source,
                action,
                reason: dec.decision.reason.clone(),
                raw_state: dec.raw_state,
            });
        }

        let gating = StartupFeedAcquisitionResult {
            total_candidates: symbols.len(),
            watchlist_candidates,
            restored_candidates,
            open: open_count as usize,
            closed: closed_count as usize,
            unknown: unknown_count as usize,
            fallback: fallback_count as usize,
            subscribed: open_count as usize,
            skipped: (closed_count + unknown_count) as usize,
            decisions: result_decisions,
        };

        let new_universe: std::collections::HashSet<crate::Security> =
            symbols.iter().cloned().collect();
        let previous_universe = {
            let mut inner = self.inner.lock().await;
            std::mem::take(&mut inner.previous_refresh_universe)
        };

        let feed_owners = {
            let inner = self.inner.lock().await;
            inner.feed_owners.clone()
        };

        let diff = compute_refresh_diff(&previous_universe, &new_universe, &feed_owners);
        let added_count = diff.added.len();
        let removed_count = diff.removed.len();
        let unchanged_count = diff.unchanged.len();

        // Auto-release: for eligible symbols, remove from restored subscriptions
        // and trigger delayed unsubscribe.
        let mut auto_release_requested: Vec<crate::Security> = Vec::new();
        let mut auto_release_skipped: Vec<crate::Security> = Vec::new();
        for sym in &diff.eligible_for_auto_release {
            // Only trigger release if not retained by Manual or PersistedIntent
            let in_manual = diff.retained_by_manual.contains(sym);
            let in_persisted = diff.retained_by_persisted.contains(sym);
            if in_manual || in_persisted {
                auto_release_skipped.push(sym.clone());
                continue;
            }
            // Remove from restored_subscriptions
            let key_basic = crate::daemon::subscription_table::SubscriptionKey::new(
                sym.clone(),
                crate::SubType::Basic,
            );
            {
                let mut inner = self.inner.lock().await;
                inner.restored_subscriptions.remove(&key_basic);
                // Remove auto ownership labels
                if let std::collections::hash_map::Entry::Occupied(mut entry) =
                    inner.feed_owners.entry(sym.clone())
                {
                    entry.get_mut().remove(&FeedOwnership::StartupAuto);
                    entry.get_mut().remove(&FeedOwnership::RuntimeRefreshAuto);
                    if entry.get().is_empty() {
                        entry.remove();
                    }
                }
            }
            // Schedule delayed unsubscribe (safe: only triggers if no remaining interests)
            self.schedule_or_run_unsubscribe(key_basic).await;
            auto_release_requested.push(sym.clone());
        }

        // Update diff with auto-release actions
        let mut diff = diff;
        diff.auto_release_requested = auto_release_requested;
        diff.auto_release_skipped = auto_release_skipped;
        let auto_release_requested_count = diff.auto_release_requested.len();
        let auto_release_skipped_count = diff.auto_release_skipped.len();

        // Store new universe for next diff
        self.inner.lock().await.previous_refresh_universe = new_universe;

        let wr = RefreshWatchlistResult { gating, diff };

        tracing::info!(
            total = wr.gating.total_candidates,
            watchlist = wr.gating.watchlist_candidates,
            restored = wr.gating.restored_candidates,
            open = wr.gating.open,
            closed = wr.gating.closed,
            subscribed = wr.gating.subscribed,
            skipped = wr.gating.skipped,
            added = added_count,
            removed = removed_count,
            unchanged = unchanged_count,
            auto_release_requested = auto_release_requested_count,
            auto_release_skipped = auto_release_skipped_count,
            "Runtime watchlist refresh completed"
        );

        self.inner.lock().await.last_refresh = RefreshStatus::Success(wr.clone());
        Ok(wr)
    }

    /// Refresh watchlist snapshot WITHOUT auto-subscribing.
    /// Used by startup feed acquisition which makes market-state-driven subscription decisions.
    pub async fn refresh_watchlist_only(
        &self,
        groups: &WatchlistGroupSelection,
        max_groups: usize,
        mode: WatchlistBootstrapMode,
    ) -> Result<WatchlistSnapshot, MooError> {
        let snapshot =
            build_watchlist_snapshot(self.client.as_ref(), groups, max_groups, mode).await?;
        self.inner.lock().await.watchlist_snapshot = snapshot.clone();
        Ok(snapshot)
    }

    pub async fn refresh_watchlist_and_subscribe(
        &self,
        groups: &WatchlistGroupSelection,
        max_groups: usize,
        mode: WatchlistBootstrapMode,
    ) -> Result<WatchlistSnapshot, MooError> {
        let snapshot =
            build_watchlist_snapshot(self.client.as_ref(), groups, max_groups, mode).await?;
        self.restore_global_subscriptions(
            snapshot
                .subscribed_from_watchlist
                .iter()
                .cloned()
                .map(|security| (security, SubType::Basic))
                .collect(),
        )
        .await?;
        self.inner.lock().await.watchlist_snapshot = snapshot.clone();
        Ok(snapshot)
    }

    /// Market-state-driven startup feed acquisition.
    /// Queries OpenD market state and subscribes only symbols classified as Open.
    /// `extra_candidates` are additional symbols (e.g. from persisted subscriptions)
    /// that should be considered alongside the watchlist universe.
    pub async fn startup_feed_acquisition(
        &self,
        extra_candidates: &[crate::Security],
    ) -> Result<StartupFeedAcquisitionResult, MooError> {
        let snapshot = self.watchlist_snapshot().await;
        let mut symbols: Vec<crate::Security> = snapshot
            .items
            .iter()
            .map(|item| item.security.clone())
            .collect();
        let watchlist_candidates = symbols.len();
        let existing: std::collections::HashSet<crate::Security> =
            symbols.iter().cloned().collect();
        for sym in extra_candidates {
            if !existing.contains(sym) {
                symbols.push(sym.clone());
            }
        }
        let restored_candidates = extra_candidates.len();
        // Label persisted intent candidates (even if not Open — ownership marks intent)
        for sym in extra_candidates {
            self.inner
                .lock()
                .await
                .feed_owners
                .entry(sym.clone())
                .or_insert_with(std::collections::HashSet::new)
                .insert(FeedOwnership::PersistedIntent);
        }
        if symbols.is_empty() {
            return Ok(StartupFeedAcquisitionResult {
                total_candidates: 0,
                watchlist_candidates,
                restored_candidates,
                open: 0,
                closed: 0,
                unknown: 0,
                fallback: 0,
                subscribed: 0,
                skipped: 0,
                decisions: Vec::new(),
            });
        }

        let provider = crate::daemon::runtime_policy::OpenDMarketSessionProvider::new(
            self.client.clone(),
            crate::daemon::runtime_policy::MarketSessionPolicy::default(),
        );
        let provider_decisions = provider.decide_for_symbols(&symbols).await;

        use crate::daemon::runtime_policy::{MarketSessionDecisionSource, MarketSessionState};

        let mut open_count = 0u64;
        let mut closed_count = 0u64;
        let mut unknown_count = 0u64;
        let mut fallback_count = 0u64;
        let mut result_decisions = Vec::new();

        for (sym, dec) in symbols.iter().zip(provider_decisions.iter()) {
            let action: StartupFeedAction;
            match dec.decision.state {
                MarketSessionState::Open => {
                    if dec.source == MarketSessionDecisionSource::PolicyFallback {
                        fallback_count += 1;
                    }
                    open_count += 1;
                    action = StartupFeedAction::SubscribeBasic;
                    self.restore_global_subscriptions(vec![(sym.clone(), crate::SubType::Basic)])
                        .await?;
                    self.add_feed_owner(sym, FeedOwnership::StartupAuto).await;
                }
                MarketSessionState::Closed => {
                    closed_count += 1;
                    action = StartupFeedAction::SkipAutoSubscribe;
                }
                MarketSessionState::Unknown => {
                    unknown_count += 1;
                    action = StartupFeedAction::SkipAutoSubscribe;
                }
            }
            result_decisions.push(StartupFeedDecision {
                security: sym.clone(),
                state: dec.decision.state,
                source: dec.source,
                action,
                reason: dec.decision.reason.clone(),
                raw_state: dec.raw_state,
            });
        }

        let result = StartupFeedAcquisitionResult {
            total_candidates: symbols.len(),
            watchlist_candidates,
            restored_candidates,
            open: open_count as usize,
            closed: closed_count as usize,
            unknown: unknown_count as usize,
            fallback: fallback_count as usize,
            subscribed: open_count as usize,
            skipped: (closed_count + unknown_count) as usize,
            decisions: result_decisions,
        };

        tracing::info!(
            total = result.total_candidates,
            watchlist = result.watchlist_candidates,
            restored = result.restored_candidates,
            open = result.open,
            closed = result.closed,
            unknown = result.unknown,
            fallback = result.fallback,
            subscribed = result.subscribed,
            skipped = result.skipped,
            "Startup feed acquisition completed"
        );

        self.inner.lock().await.startup_feed_result = StartupFeedStatus::Success(result.clone());
        Ok(result)
    }

    /// Add a feed ownership label for a security.
    async fn add_feed_owner(&self, security: &crate::Security, owner: FeedOwnership) {
        self.inner
            .lock()
            .await
            .feed_owners
            .entry(security.clone())
            .or_insert_with(std::collections::HashSet::new)
            .insert(owner);
    }

    /// Remove a feed ownership label for a security.
    /// Test-only: set the previous refresh universe for diff testing.
    /// Intentionally public for integration test access.
    /// Do not use in production IPC paths.
    pub async fn test_set_previous_refresh_universe(
        &self,
        universe: std::collections::HashSet<crate::Security>,
    ) {
        self.inner.lock().await.previous_refresh_universe = universe;
    }

    /// Test-only: replace the current watchlist snapshot.
    /// Intentionally public for integration test access.
    /// Do not use in production IPC paths.
    pub async fn test_set_watchlist_snapshot(&self, snapshot: crate::WatchlistSnapshot) {
        self.inner.lock().await.watchlist_snapshot = snapshot;
    }

    /// Test-only: add a restored subscription entry.
    /// Intentionally public for integration test access.
    /// Do not use in production IPC paths.
    pub async fn test_add_restored_subscription(
        &self,
        security: crate::Security,
        sub_type: crate::SubType,
    ) {
        let key = crate::daemon::subscription_table::SubscriptionKey::new(security, sub_type);
        self.inner.lock().await.restored_subscriptions.insert(key);
    }

    /// Test-only: check if a security is in restored subscriptions.
    /// Intentionally public for integration test access.
    /// Do not use in production IPC paths.
    pub async fn test_is_restored_subscription(
        &self,
        security: &crate::Security,
        sub_type: crate::SubType,
    ) -> bool {
        let key =
            crate::daemon::subscription_table::SubscriptionKey::new(security.clone(), sub_type);
        self.inner
            .lock()
            .await
            .restored_subscriptions
            .contains(&key)
    }

    /// Test-only: add a feed owner for a security.
    /// Intentionally public for integration test access.
    /// Do not use in production IPC paths.
    pub async fn test_add_feed_owner(&self, security: crate::Security, owner: FeedOwnership) {
        self.inner
            .lock()
            .await
            .feed_owners
            .entry(security)
            .or_insert_with(std::collections::HashSet::new)
            .insert(owner);
    }

    /// Test-only: get feed owners for a security.
    /// This is intentionally public for integration test access.
    /// Do not use in production IPC paths.
    pub async fn test_get_feed_owners(
        &self,
        security: &crate::Security,
    ) -> std::collections::HashSet<FeedOwnership> {
        self.inner
            .lock()
            .await
            .feed_owners
            .get(security)
            .cloned()
            .unwrap_or_default()
    }

    #[allow(dead_code)]
    async fn remove_feed_owner(&self, security: &crate::Security, owner: FeedOwnership) {
        let mut inner = self.inner.lock().await;
        if let std::collections::hash_map::Entry::Occupied(mut entry) =
            inner.feed_owners.entry(security.clone())
        {
            entry.get_mut().remove(&owner);
            if entry.get().is_empty() {
                entry.remove();
            }
        }
    }

    /// Set diagnostic override flags for operational safety visibility.
    pub async fn set_diagnostics(&self, diagnostics: crate::daemon::DaemonDiagnosticsStatus) {
        self.inner.lock().await.diagnostics = diagnostics;
    }

    /// Set startup feed status to Failed. Called from daemon binary on acquisition failure.
    pub async fn set_startup_feed_failed(
        &self,
        kind: crate::daemon::service::StartupFeedFailureKind,
        message: String,
    ) {
        let previous = self.inner.lock().await.startup_feed_result.clone();
        let previous_present = matches!(previous, StartupFeedStatus::Success(_));
        self.inner.lock().await.startup_feed_result =
            StartupFeedStatus::Failed(crate::daemon::service::StartupFeedFailure {
                kind,
                message,
                previous_result_present: previous_present,
                failed_at_unix_ms: Some(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as i64,
                ),
            });
    }

    pub async fn watchlist_snapshot(&self) -> WatchlistSnapshot {
        self.inner.lock().await.watchlist_snapshot.clone()
    }

    pub async fn watchlist_view(&self) -> WatchlistView {
        let inner = self.inner.lock().await;
        watchlist_view_from_snapshot(
            &inner.watchlist_snapshot,
            |security| inner.snapshots.get(security).cloned(),
            |security, _sub_type| {
                is_basic_subscribed(&inner.table, &inner.restored_subscriptions, security)
            },
            |security| {
                inner
                    .feed_leases
                    .has_active_lease(security, &MarketDataFeed::BasicQuote)
            },
        )
    }

    pub async fn symbol_view(&self, security: Security) -> SymbolView {
        let inner = self.inner.lock().await;
        let quote = inner.snapshots.get(&security).cloned();
        let order_book_present = inner.order_books.contains_key(&security);
        let ticker_present = inner.ticker_cache.contains_key(&security);
        let timeline_present = inner.timeline_cache.contains_key(&security);
        let requested_security = security.clone();
        symbol_view(
            security,
            quote,
            order_book_present,
            ticker_present,
            timeline_present,
            |feed| {
                inner
                    .feed_leases
                    .has_active_lease(&requested_security, feed)
            },
        )
    }

    /// Ensure feed leases for a specific owner (called from IPC session).
    /// Validate that a security is within the current product/service scope.
    /// Returns `ServiceNotProvided` for instrument types outside application scope.
    /// The rejection message is product-scope based, not a daemon-level ban.
    pub fn ensure_supported_watch_security(security: &Security) -> Result<(), MooError> {
        if !security.is_supported_market_data() {
            return Err(MooError::ServiceNotProvided(format!(
                "service not provided for this instrument type: {:?} {}",
                security.market, security.code
            )));
        }
        Ok(())
    }

    pub async fn ensure_symbol_feeds_for(
        &self,
        owner: FeedLeaseOwner,
        security: Security,
        feeds: Vec<MarketDataFeed>,
    ) -> Result<SymbolView, MooError> {
        Self::ensure_supported_watch_security(&security)?;
        let (
            should_prepare_basic_quote,
            should_prepare_order_book,
            should_prepare_ticker,
            should_prepare_kline_periods,
            should_prepare_timeline,
        ) = {
            let mut inner = self.inner.lock().await;
            let mut first_basic_quote_lease = false;
            let mut first_order_book_lease = false;
            let mut first_ticker_lease = false;
            let mut first_timeline_lease = false;
            for feed in &feeds {
                let inserted = inner
                    .feed_leases
                    .ensure(owner, security.clone(), feed.clone());
                if inserted && feed == &MarketDataFeed::BasicQuote {
                    first_basic_quote_lease = inner.feed_leases.owner_count(&security, feed) == 1;
                }
                if inserted && feed == &MarketDataFeed::OrderBook {
                    first_order_book_lease = inner.feed_leases.owner_count(&security, feed) == 1;
                }
                if inserted && feed == &MarketDataFeed::Ticker {
                    first_ticker_lease = inner.feed_leases.owner_count(&security, feed) == 1;
                }
                if inserted && feed == &MarketDataFeed::Timeline {
                    first_timeline_lease = true;
                }
            }
            if basic_quote_requested(&feeds) {
                inner.basic_quote_partial_released.remove(&security);
                inner.basic_quote_final_released.remove(&security);
                if inner
                    .basic_quote_pending_unsubscribes
                    .remove(&security)
                    .is_some()
                {
                    tracing::debug!(
                        ?security,
                        "cancelled pending BasicQuote delayed unsubscribe"
                    );
                }
            }
            if order_book_requested(&feeds) {
                inner.order_book_partial_released.remove(&security);
                inner.order_book_final_released.remove(&security);
                if inner
                    .order_book_pending_unsubscribes
                    .remove(&security)
                    .is_some()
                {
                    tracing::debug!(?security, "cancelled pending OrderBook delayed unsubscribe");
                }
            }
            if ticker_requested(&feeds) {
                inner.ticker_partial_released.remove(&security);
                inner.ticker_final_released.remove(&security);
                if inner
                    .ticker_pending_unsubscribes
                    .remove(&security)
                    .is_some()
                {
                    tracing::debug!(?security, "cancelled pending Ticker delayed unsubscribe");
                }
            }
            if feeds.iter().any(|f| f == &MarketDataFeed::Timeline) {
                inner.timeline_pending_unsubscribes.remove(&security);
            }
            let should_prepare_kline_periods: Vec<KlinePeriod> = feeds
                .iter()
                .filter_map(|feed| match feed {
                    MarketDataFeed::Kline { period } => {
                        inner
                            .kline_pending_unsubscribes
                            .remove(&(security.clone(), *period));
                        let is_first = inner.feed_leases.owner_count(&security, feed) == 1;
                        if is_first {
                            Some(*period)
                        } else {
                            None
                        }
                    }
                    _ => None,
                })
                .collect();
            (
                basic_quote_requested(&feeds) && first_basic_quote_lease,
                order_book_requested(&feeds) && first_order_book_lease,
                ticker_requested(&feeds) && first_ticker_lease,
                should_prepare_kline_periods,
                feeds.iter().any(|f| f == &MarketDataFeed::Timeline) && first_timeline_lease,
            )
        };
        if should_prepare_basic_quote {
            self.ensure_basic_quote_opend_subscription(&security).await;
        }
        if basic_quote_requested(&feeds) {
            self.refresh_basic_quote_cache_if_missing(&security).await;
        }
        if order_book_requested(&feeds) {
            self.refresh_order_book_cache_if_missing(&security).await;
        }
        if should_prepare_order_book {
            self.ensure_order_book_opend_subscription(&security).await;
        }
        if ticker_requested(&feeds) {
            self.refresh_ticker_cache_if_missing(&security).await;
        }
        if should_prepare_ticker {
            self.ensure_ticker_opend_subscription(&security).await;
        }
        // Refresh candles cache for each requested Kline period
        for feed in &feeds {
            if let MarketDataFeed::Kline { period } = feed {
                self.refresh_candles_cache_if_missing(&security, *period)
                    .await;
            }
        }
        // Refresh timeline cache if Timeline feed is requested
        if feeds.iter().any(|f| f == &MarketDataFeed::Timeline) {
            self.refresh_timeline_cache_if_missing(&security).await;
        }
        // Subscribe for first-active Kline periods
        for period in should_prepare_kline_periods {
            self.ensure_kline_opend_subscription(&security, period)
                .await;
        }
        if should_prepare_timeline {
            self.ensure_timeline_opend_subscription(&security).await;
        }
        Ok(self.symbol_view(security).await)
    }

    async fn ensure_order_book_opend_subscription(&self, security: &Security) {
        {
            let inner = self.inner.lock().await;
            if inner.order_book_opend_subscribed.contains(security) {
                return;
            }
        }
        match self
            .client
            .subscribe(vec![security.clone()], vec![SubType::OrderBook])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.order_book_opend_subscribed.insert(security.clone());
                inner.order_book_subscribe_failed.remove(security);
                inner.stats.opend_subscribe_requests += 1;
            }
            Err(err) => {
                self.inner
                    .lock()
                    .await
                    .order_book_subscribe_failed
                    .insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    "OrderBook OpenD subscribe failed during EnsureSymbolFeeds"
                );
            }
        }
    }

    async fn ensure_basic_quote_opend_subscription(&self, security: &Security) {
        {
            let inner = self.inner.lock().await;
            if inner.basic_quote_opend_subscribed.contains(security) {
                return;
            }
        }
        match self
            .client
            .subscribe(vec![security.clone()], vec![SubType::Basic])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.basic_quote_opend_subscribed.insert(security.clone());
                inner.basic_quote_subscribe_failed.remove(security);
                inner.stats.opend_subscribe_requests += 1;
            }
            Err(err) => {
                self.inner
                    .lock()
                    .await
                    .basic_quote_subscribe_failed
                    .insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    "BasicQuote OpenD subscribe failed during EnsureSymbolFeeds"
                );
            }
        }
    }

    pub async fn basic_quote_policy_state(&self, security: &Security) -> BasicQuoteFeedPolicyState {
        let inner = self.inner.lock().await;
        let cache_present = inner.snapshots.get(security).is_some();
        let active = inner
            .feed_leases
            .has_active_lease(security, &MarketDataFeed::BasicQuote);
        if active {
            if inner.basic_quote_partial_released.contains(security) {
                BasicQuoteFeedPolicyState::ReleaseRemovedOwnerOthersRemain
            } else if inner.basic_quote_refresh_failed.contains(security) {
                BasicQuoteFeedPolicyState::RefreshFailedLeaseRemains
            } else if cache_present {
                BasicQuoteFeedPolicyState::ActiveGuiLeaseCacheHit
            } else if inner.basic_quote_refresh_attempted.contains(security) {
                BasicQuoteFeedPolicyState::ActiveGuiLeaseCacheMissRefreshAttempted
            } else {
                BasicQuoteFeedPolicyState::NoActiveGuiLease { cache_present }
            }
        } else if inner.basic_quote_final_released.contains(security) {
            BasicQuoteFeedPolicyState::AllOwnersReleasedIntentInactive { cache_present }
        } else {
            BasicQuoteFeedPolicyState::NoActiveGuiLease { cache_present }
        }
    }

    async fn refresh_basic_quote_cache_if_missing(&self, security: &Security) {
        {
            let mut inner = self.inner.lock().await;
            if inner.snapshots.get(security).is_some() {
                inner.basic_quote_refresh_failed.remove(security);
                return;
            }
            inner.basic_quote_refresh_attempted.insert(security.clone());
            inner.stats.opend_get_basic_quote_requests += 1;
        }

        match self.client.get_basic_quote(vec![security.clone()]).await {
            Ok(results) => {
                let mut inner = self.inner.lock().await;
                for result in results {
                    if let Some(quote) = result.quote {
                        inner.basic_quote_refresh_failed.remove(&quote.security);
                        inner.snapshots.update(quote);
                    }
                }
            }
            Err(err) => {
                self.inner
                    .lock()
                    .await
                    .basic_quote_refresh_failed
                    .insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    "BasicQuote cache refresh failed during EnsureSymbolFeeds"
                );
            }
        }
    }

    async fn refresh_order_book_cache_if_missing(&self, security: &Security) {
        {
            let inner = self.inner.lock().await;
            if inner.order_books.contains_key(security) {
                return;
            }
        }

        match self.client.get_order_book(vec![security.clone()]).await {
            Ok(results) => {
                let mut inner = self.inner.lock().await;
                for result in results {
                    if let Some(snapshot) = result.snapshot {
                        inner.order_books.insert(snapshot.symbol.clone(), snapshot);
                    }
                }
            }
            Err(err) => {
                tracing::warn!(
                    ?security,
                    error = %err,
                    "OrderBook cache refresh failed during EnsureSymbolFeeds"
                );
            }
        }
    }

    async fn refresh_ticker_cache_if_missing(&self, security: &Security) {
        {
            let inner = self.inner.lock().await;
            if inner.ticker_cache.contains_key(security) {
                return;
            }
        }

        match self.client.get_ticker(security.clone(), 100).await {
            Ok(result) => {
                let mut inner = self.inner.lock().await;
                inner.ticker_cache.insert(result.security.clone(), result);
            }
            Err(err) => {
                tracing::warn!(
                    ?security,
                    error = %err,
                    "Ticker cache refresh failed during EnsureSymbolFeeds"
                );
            }
        }
    }

    async fn refresh_candles_cache_if_missing(&self, security: &Security, period: KlinePeriod) {
        {
            let inner = self.inner.lock().await;
            if inner
                .candles_cache
                .contains_key(&(security.clone(), period))
            {
                return;
            }
        }

        // Use Qot_RequestHistoryKL (3103) with dynamic date range
        let now = crate::daemon::runtime_policy::today_date_string();
        let lookback = crate::daemon::runtime_policy::default_lookback_days_for_period(period);
        let (begin, end) = crate::daemon::runtime_policy::history_kline_date_range(&now, lookback);
        match self
            .client
            .request_history_kline(security.clone(), period, &begin, &end, 200)
            .await
        {
            Ok(result) => {
                let candles: Vec<crate::CandleView> = result.candles;
                let get_candles_result = crate::GetCandlesResult {
                    security: security.clone(),
                    period,
                    candles,
                    update_time: None,
                    freshness: result.freshness,
                };
                let key = (security.clone(), period);
                let mut inner = self.inner.lock().await;
                inner.candles_cache.insert(key, get_candles_result);
            }
            Err(err) => {
                tracing::warn!(
                    ?security,
                    ?period,
                    error = %err,
                    "Candles cache refresh failed via RequestHistoryKL"
                );
            }
        }
    }

    /// Release feed leases for a specific owner (called from IPC session).
    pub async fn release_symbol_feeds_for(
        &self,
        owner: FeedLeaseOwner,
        security: Security,
        feeds: Vec<MarketDataFeed>,
    ) -> Result<SymbolView, MooError> {
        {
            let mut inner = self.inner.lock().await;
            for feed in &feeds {
                let released = inner.feed_leases.release(owner, &security, feed);
                if released && feed == &MarketDataFeed::BasicQuote {
                    if inner
                        .feed_leases
                        .has_active_lease(&security, &MarketDataFeed::BasicQuote)
                    {
                        inner.basic_quote_partial_released.insert(security.clone());
                    } else {
                        inner.basic_quote_partial_released.remove(&security);
                        inner.basic_quote_final_released.insert(security.clone());
                        if inner.basic_quote_opend_subscribed.contains(&security) {
                            let due_at = Instant::now() + self.basic_quote_unsub_delay;
                            inner
                                .basic_quote_pending_unsubscribes
                                .insert(security.clone(), due_at);
                            tracing::debug!(
                                ?security,
                                delay_ms = self.basic_quote_unsub_delay.as_millis(),
                                "scheduled BasicQuote delayed unsubscribe"
                            );
                        }
                    }
                }
                if released && feed == &MarketDataFeed::OrderBook {
                    if inner
                        .feed_leases
                        .has_active_lease(&security, &MarketDataFeed::OrderBook)
                    {
                        inner.order_book_partial_released.insert(security.clone());
                    } else {
                        inner.order_book_partial_released.remove(&security);
                        inner.order_book_final_released.insert(security.clone());
                        if inner.order_book_opend_subscribed.contains(&security) {
                            let due_at = Instant::now() + self.order_book_unsub_delay;
                            inner
                                .order_book_pending_unsubscribes
                                .insert(security.clone(), due_at);
                            tracing::debug!(
                                ?security,
                                delay_ms = self.order_book_unsub_delay.as_millis(),
                                "scheduled OrderBook delayed unsubscribe"
                            );
                        }
                    }
                }
                if released && feed == &MarketDataFeed::Ticker {
                    if inner
                        .feed_leases
                        .has_active_lease(&security, &MarketDataFeed::Ticker)
                    {
                        inner.ticker_partial_released.insert(security.clone());
                    } else {
                        inner.ticker_partial_released.remove(&security);
                        inner.ticker_final_released.insert(security.clone());
                        if inner.ticker_opend_subscribed.contains(&security) {
                            let due_at = Instant::now() + self.ticker_unsub_delay;
                            inner
                                .ticker_pending_unsubscribes
                                .insert(security.clone(), due_at);
                            tracing::debug!(
                                ?security,
                                delay_ms = self.ticker_unsub_delay.as_millis(),
                                "scheduled Ticker delayed unsubscribe"
                            );
                        }
                    }
                }
                if released && feed == &MarketDataFeed::Timeline {
                    if inner
                        .feed_leases
                        .has_active_lease(&security, &MarketDataFeed::Timeline)
                    {
                        // other owners remain
                    } else {
                        inner.timeline_pending_unsubscribes.remove(&security);
                        if inner.timeline_opend_subscribed.contains(&security) {
                            let due_at = Instant::now() + self.timeline_unsub_delay;
                            inner
                                .timeline_pending_unsubscribes
                                .insert(security.clone(), due_at);
                            tracing::debug!(
                                ?security,
                                delay_ms = self.timeline_unsub_delay.as_millis(),
                                "scheduled Timeline delayed unsubscribe"
                            );
                        }
                    }
                }
                if released {
                    if let MarketDataFeed::Kline { period } = feed {
                        let key = (security.clone(), *period);
                        if inner
                            .feed_leases
                            .has_active_lease(&security, &MarketDataFeed::Kline { period: *period })
                        {
                            // partial release - other owners remain, no action
                        } else {
                            inner.kline_pending_unsubscribes.remove(&key);
                            if inner.kline_opend_subscribed.contains(&key) {
                                let due_at = Instant::now() + self.kline_unsub_delay;
                                inner.kline_pending_unsubscribes.insert(key, due_at);
                                tracing::debug!(
                                    ?security,
                                    ?period,
                                    delay_ms = self.kline_unsub_delay.as_millis(),
                                    "scheduled Kline delayed unsubscribe"
                                );
                            }
                        }
                    }
                }
            }
        }
        Ok(self.symbol_view(security).await)
    }

    pub async fn basic_quote_pending_unsubscribe_count(&self) -> usize {
        self.inner
            .lock()
            .await
            .basic_quote_pending_unsubscribes
            .len()
    }

    pub async fn basic_quote_policy_stats(&self) -> BasicQuotePolicyStats {
        let inner = self.inner.lock().await;
        basic_quote_policy_stats_from_inner(&inner)
    }

    pub async fn order_book_policy_stats(&self) -> OrderBookPolicyStats {
        let inner = self.inner.lock().await;
        order_book_policy_stats_from_inner(&inner)
    }

    pub async fn ticker_policy_stats(&self) -> TickerPolicyStats {
        let inner = self.inner.lock().await;
        ticker_policy_stats_from_inner(&inner)
    }

    pub async fn kline_policy_stats(&self) -> KlinePolicyStats {
        let inner = self.inner.lock().await;
        kline_policy_stats_from_inner(&inner)
    }

    pub async fn timeline_policy_stats(&self) -> TimelinePolicyStats {
        let inner = self.inner.lock().await;
        timeline_policy_stats_from_inner(&inner)
    }

    pub async fn basic_quote_is_opend_subscribed(&self, security: &Security) -> bool {
        self.inner
            .lock()
            .await
            .basic_quote_opend_subscribed
            .contains(security)
    }

    pub async fn basic_quote_pending_unsubscribe_due_in(
        &self,
        security: &Security,
    ) -> Option<Duration> {
        let inner = self.inner.lock().await;
        let now = Instant::now();
        inner
            .basic_quote_pending_unsubscribes
            .get(security)
            .map(|due_at| due_at.saturating_duration_since(now))
    }

    pub async fn drain_due_basic_quote_unsubscribes(&self) {
        let due = {
            let mut inner = self.inner.lock().await;
            let now = Instant::now();
            let due = inner
                .basic_quote_pending_unsubscribes
                .iter()
                .filter_map(|(security, due_at)| {
                    if *due_at <= now {
                        Some(security.clone())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            for security in &due {
                inner.basic_quote_pending_unsubscribes.remove(security);
            }
            due
        };
        for security in due {
            self.run_basic_quote_unsubscribe_if_still_due(security)
                .await;
        }
    }

    async fn run_basic_quote_unsubscribe_if_still_due(&self, security: Security) {
        {
            let inner = self.inner.lock().await;
            if inner
                .feed_leases
                .has_active_lease(&security, &MarketDataFeed::BasicQuote)
                || !inner.basic_quote_opend_subscribed.contains(&security)
            {
                return;
            }
        }
        match self
            .client
            .unsubscribe(vec![security.clone()], vec![SubType::Basic])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.basic_quote_opend_subscribed.remove(&security);
                inner.basic_quote_unsubscribe_failed.remove(&security);
                inner.stats.opend_unsubscribe_requests += 1;
            }
            Err(err) => {
                let mut inner = self.inner.lock().await;
                let retry_due_at = Instant::now() + self.basic_quote_unsub_delay;
                inner
                    .basic_quote_pending_unsubscribes
                    .insert(security.clone(), retry_due_at);
                inner
                    .basic_quote_unsubscribe_failed
                    .insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    retry_delay_ms = self.basic_quote_unsub_delay.as_millis(),
                    "BasicQuote delayed OpenD unsubscribe failed; rescheduled"
                );
            }
        }
    }

    pub async fn drain_due_order_book_unsubscribes(&self) {
        let due = {
            let mut inner = self.inner.lock().await;
            let now = Instant::now();
            let due = inner
                .order_book_pending_unsubscribes
                .iter()
                .filter_map(|(security, due_at)| {
                    if *due_at <= now {
                        Some(security.clone())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            for security in &due {
                inner.order_book_pending_unsubscribes.remove(security);
            }
            due
        };
        for security in due {
            self.run_order_book_unsubscribe_if_still_due(security).await;
        }
    }

    async fn run_order_book_unsubscribe_if_still_due(&self, security: Security) {
        {
            let inner = self.inner.lock().await;
            if inner
                .feed_leases
                .has_active_lease(&security, &MarketDataFeed::OrderBook)
                || !inner.order_book_opend_subscribed.contains(&security)
            {
                return;
            }
        }
        match self
            .client
            .unsubscribe(vec![security.clone()], vec![SubType::OrderBook])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.order_book_opend_subscribed.remove(&security);
                inner.order_book_unsubscribe_failed.remove(&security);
                inner.stats.opend_unsubscribe_requests += 1;
            }
            Err(err) => {
                let mut inner = self.inner.lock().await;
                let retry_due_at = Instant::now() + self.order_book_unsub_delay;
                inner
                    .order_book_pending_unsubscribes
                    .insert(security.clone(), retry_due_at);
                inner.order_book_unsubscribe_failed.insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    retry_delay_ms = self.order_book_unsub_delay.as_millis(),
                    "OrderBook delayed OpenD unsubscribe failed; rescheduled"
                );
            }
        }
    }

    pub async fn order_book_pending_unsubscribe_count(&self) -> usize {
        self.inner
            .lock()
            .await
            .order_book_pending_unsubscribes
            .len()
    }

    pub async fn order_book_is_opend_subscribed(&self, security: &Security) -> bool {
        self.inner
            .lock()
            .await
            .order_book_opend_subscribed
            .contains(security)
    }

    pub async fn order_book_pending_unsubscribe_due_in(
        &self,
        security: &Security,
    ) -> Option<Duration> {
        let inner = self.inner.lock().await;
        let now = Instant::now();
        inner
            .order_book_pending_unsubscribes
            .get(security)
            .map(|due_at| due_at.saturating_duration_since(now))
    }

    async fn ensure_ticker_opend_subscription(&self, security: &Security) {
        {
            let inner = self.inner.lock().await;
            if inner.ticker_opend_subscribed.contains(security) {
                return;
            }
        }
        match self
            .client
            .subscribe(vec![security.clone()], vec![SubType::Ticker])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.ticker_opend_subscribed.insert(security.clone());
                inner.ticker_subscribe_failed.remove(security);
                inner.stats.opend_subscribe_requests += 1;
            }
            Err(err) => {
                self.inner
                    .lock()
                    .await
                    .ticker_subscribe_failed
                    .insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    "Ticker OpenD subscribe failed during EnsureSymbolFeeds"
                );
            }
        }
    }

    pub async fn drain_due_ticker_unsubscribes(&self) {
        let due = {
            let mut inner = self.inner.lock().await;
            let now = Instant::now();
            let due = inner
                .ticker_pending_unsubscribes
                .iter()
                .filter_map(|(security, due_at)| {
                    if *due_at <= now {
                        Some(security.clone())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            for security in &due {
                inner.ticker_pending_unsubscribes.remove(security);
            }
            due
        };
        for security in due {
            self.run_ticker_unsubscribe_if_still_due(security).await;
        }
    }

    async fn run_ticker_unsubscribe_if_still_due(&self, security: Security) {
        {
            let inner = self.inner.lock().await;
            if inner
                .feed_leases
                .has_active_lease(&security, &MarketDataFeed::Ticker)
                || !inner.ticker_opend_subscribed.contains(&security)
            {
                return;
            }
        }
        match self
            .client
            .unsubscribe(vec![security.clone()], vec![SubType::Ticker])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.ticker_opend_subscribed.remove(&security);
                inner.ticker_unsubscribe_failed.remove(&security);
                inner.stats.opend_unsubscribe_requests += 1;
            }
            Err(err) => {
                let mut inner = self.inner.lock().await;
                let retry_due_at = Instant::now() + self.ticker_unsub_delay;
                inner
                    .ticker_pending_unsubscribes
                    .insert(security.clone(), retry_due_at);
                inner.ticker_unsubscribe_failed.insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    retry_delay_ms = self.ticker_unsub_delay.as_millis(),
                    "Ticker delayed OpenD unsubscribe failed; rescheduled"
                );
            }
        }
    }

    pub async fn ticker_pending_unsubscribe_count(&self) -> usize {
        self.inner.lock().await.ticker_pending_unsubscribes.len()
    }

    pub async fn ticker_is_opend_subscribed(&self, security: &Security) -> bool {
        self.inner
            .lock()
            .await
            .ticker_opend_subscribed
            .contains(security)
    }

    pub async fn ticker_pending_unsubscribe_due_in(&self, security: &Security) -> Option<Duration> {
        let inner = self.inner.lock().await;
        let now = Instant::now();
        inner
            .ticker_pending_unsubscribes
            .get(security)
            .map(|due_at| due_at.saturating_duration_since(now))
    }

    pub async fn kline_pending_unsubscribe_due_in(
        &self,
        security: &Security,
        period: KlinePeriod,
    ) -> Option<Duration> {
        let key = (security.clone(), period);
        let inner = self.inner.lock().await;
        let now = Instant::now();
        inner
            .kline_pending_unsubscribes
            .get(&key)
            .map(|due_at| due_at.saturating_duration_since(now))
    }

    async fn ensure_kline_opend_subscription(&self, security: &Security, period: KlinePeriod) {
        let key = (security.clone(), period);
        {
            let inner = self.inner.lock().await;
            if inner.kline_opend_subscribed.contains(&key) {
                return;
            }
        }
        match self
            .client
            .subscribe(vec![security.clone()], vec![SubType::Kline(period)])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.kline_opend_subscribed.insert(key.clone());
                inner.kline_subscribe_failed.remove(&key);
                inner.stats.opend_subscribe_requests += 1;
            }
            Err(err) => {
                self.inner.lock().await.kline_subscribe_failed.insert(key);
                tracing::warn!(
                    ?security,
                    ?period,
                    error = %err,
                    "Kline OpenD subscribe failed during EnsureSymbolFeeds"
                );
            }
        }
    }

    pub async fn drain_due_kline_unsubscribes(&self) {
        let due = {
            let mut inner = self.inner.lock().await;
            let now = Instant::now();
            let due = inner
                .kline_pending_unsubscribes
                .iter()
                .filter_map(|(key, due_at)| {
                    if *due_at <= now {
                        Some(key.clone())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            for key in &due {
                inner.kline_pending_unsubscribes.remove(key);
            }
            due
        };
        for (security, period) in due {
            self.run_kline_unsubscribe_if_still_due(security, period)
                .await;
        }
    }

    async fn run_kline_unsubscribe_if_still_due(&self, security: Security, period: KlinePeriod) {
        let key = (security.clone(), period);
        {
            let inner = self.inner.lock().await;
            if inner
                .feed_leases
                .has_active_lease(&security, &MarketDataFeed::Kline { period })
                || !inner.kline_opend_subscribed.contains(&key)
            {
                return;
            }
        }
        match self
            .client
            .unsubscribe(vec![security.clone()], vec![SubType::Kline(period)])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.kline_opend_subscribed.remove(&key);
                inner.kline_unsubscribe_failed.remove(&key);
                inner.stats.opend_unsubscribe_requests += 1;
            }
            Err(err) => {
                let mut inner = self.inner.lock().await;
                let retry_due_at = Instant::now() + self.kline_unsub_delay;
                inner
                    .kline_pending_unsubscribes
                    .insert(key.clone(), retry_due_at);
                inner.kline_unsubscribe_failed.insert(key);
                tracing::warn!(
                    ?security,
                    ?period,
                    error = %err,
                    retry_delay_ms = self.kline_unsub_delay.as_millis(),
                    "Kline delayed OpenD unsubscribe failed; rescheduled"
                );
            }
        }
    }

    pub async fn kline_is_opend_subscribed(
        &self,
        security: &Security,
        period: KlinePeriod,
    ) -> bool {
        let key = (security.clone(), period);
        self.inner
            .lock()
            .await
            .kline_opend_subscribed
            .contains(&key)
    }

    async fn ensure_timeline_opend_subscription(&self, security: &Security) {
        {
            let inner = self.inner.lock().await;
            if inner.timeline_opend_subscribed.contains(security) {
                return;
            }
        }
        match self
            .client
            .subscribe(vec![security.clone()], vec![SubType::Timeline])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.timeline_opend_subscribed.insert(security.clone());
                inner.timeline_subscribe_failed.remove(security);
                inner.stats.opend_subscribe_requests += 1;
            }
            Err(err) => {
                self.inner
                    .lock()
                    .await
                    .timeline_subscribe_failed
                    .insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    "Timeline OpenD subscribe failed during EnsureSymbolFeeds"
                );
            }
        }
    }

    pub async fn drain_due_timeline_unsubscribes(&self) {
        let due = {
            let mut inner = self.inner.lock().await;
            let now = Instant::now();
            let due = inner
                .timeline_pending_unsubscribes
                .iter()
                .filter_map(|(security, due_at)| {
                    if *due_at <= now {
                        Some(security.clone())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            for security in &due {
                inner.timeline_pending_unsubscribes.remove(security);
            }
            due
        };
        for security in due {
            self.run_timeline_unsubscribe_if_still_due(security).await;
        }
    }

    async fn run_timeline_unsubscribe_if_still_due(&self, security: Security) {
        {
            let inner = self.inner.lock().await;
            if inner
                .feed_leases
                .has_active_lease(&security, &MarketDataFeed::Timeline)
                || !inner.timeline_opend_subscribed.contains(&security)
            {
                return;
            }
        }
        match self
            .client
            .unsubscribe(vec![security.clone()], vec![SubType::Timeline])
            .await
        {
            Ok(()) => {
                let mut inner = self.inner.lock().await;
                inner.timeline_opend_subscribed.remove(&security);
                inner.timeline_unsubscribe_failed.remove(&security);
                inner.stats.opend_unsubscribe_requests += 1;
            }
            Err(err) => {
                let mut inner = self.inner.lock().await;
                let retry_due_at = Instant::now() + self.timeline_unsub_delay;
                inner
                    .timeline_pending_unsubscribes
                    .insert(security.clone(), retry_due_at);
                inner.timeline_unsubscribe_failed.insert(security.clone());
                tracing::warn!(
                    ?security,
                    error = %err,
                    retry_delay_ms = self.timeline_unsub_delay.as_millis(),
                    "Timeline delayed OpenD unsubscribe failed; rescheduled"
                );
            }
        }
    }

    pub async fn timeline_is_opend_subscribed(&self, security: &Security) -> bool {
        self.inner
            .lock()
            .await
            .timeline_opend_subscribed
            .contains(security)
    }

    pub async fn timeline_pending_unsubscribe_count(&self) -> usize {
        self.inner.lock().await.timeline_pending_unsubscribes.len()
    }

    pub async fn timeline_pending_unsubscribe_due_in(
        &self,
        security: &Security,
    ) -> Option<Duration> {
        let inner = self.inner.lock().await;
        let now = Instant::now();
        inner
            .timeline_pending_unsubscribes
            .get(security)
            .map(|due_at| due_at.saturating_duration_since(now))
    }

    /// Subscribe to daemon-originated IPC events.
    /// Returns a receiver that can be used by an IPC session.
    pub async fn subscribe_events(&self) -> tokio::sync::broadcast::Receiver<IpcEvent> {
        self.inner.lock().await.event_broadcast.subscribe()
    }

    /// Broadcast an event to all connected IPC session event subscribers.
    pub async fn broadcast_event(&self, event: IpcEvent) {
        let _ = self.inner.lock().await.event_broadcast.send(event);
    }

    /// Compatibility helper for tests.
    ///
    /// Uses a synthetic `FeedLeaseOwner(SubscriberId(0))` as a placeholder
    /// for single-owner test scenarios. Do not use in production IPC paths.
    #[doc(hidden)]
    pub async fn ensure_symbol_feeds(
        &self,
        security: Security,
        feeds: Vec<MarketDataFeed>,
    ) -> Result<SymbolView, MooError> {
        self.ensure_symbol_feeds_for(FeedLeaseOwner(SubscriberId(0)), security, feeds)
            .await
    }

    /// Compatibility helper for tests.
    ///
    /// Uses a synthetic `FeedLeaseOwner(SubscriberId(0))` as a placeholder
    /// for single-owner test scenarios. Do not use in production IPC paths.
    #[doc(hidden)]
    pub async fn release_symbol_feeds(
        &self,
        security: Security,
        feeds: Vec<MarketDataFeed>,
    ) -> Result<SymbolView, MooError> {
        self.release_symbol_feeds_for(FeedLeaseOwner(SubscriberId(0)), security, feeds)
            .await
    }

    #[doc(hidden)]
    pub async fn update_ticker_snapshot(&self, result: GetTickerResult) {
        self.inner
            .lock()
            .await
            .ticker_cache
            .insert(result.security.clone(), result);
    }

    #[doc(hidden)]
    pub async fn update_candles_snapshot(&self, result: GetCandlesResult) {
        let key = (result.security.clone(), result.period);
        self.inner.lock().await.candles_cache.insert(key, result);
    }

    #[doc(hidden)]
    pub async fn update_order_book_snapshot(&self, snapshot: OrderBookSnapshot) {
        self.inner
            .lock()
            .await
            .order_books
            .insert(snapshot.symbol.clone(), snapshot);
    }

    pub async fn order_book_view(&self, security: Security) -> OrderBookView {
        let inner = self.inner.lock().await;
        let requested = inner
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::OrderBook);
        let snapshot = inner.order_books.get(&security).cloned();
        order_book_view(security, snapshot, requested)
    }

    pub async fn ticker_view(&self, security: Security, limit: usize) -> TickerView {
        let inner = self.inner.lock().await;
        let requested = inner
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Ticker);
        let ticker = inner.ticker_cache.get(&security);
        ticker_view(security, ticker, requested, limit)
    }

    pub async fn candles_view(
        &self,
        security: Security,
        period: KlinePeriod,
        limit: usize,
    ) -> CandlesView {
        // Check cache first
        let has_cached = {
            let inner = self.inner.lock().await;
            inner
                .candles_cache
                .contains_key(&(security.clone(), period))
        };

        if !has_cached {
            // Fetch from OpenD on cache miss using Qot_RequestHistoryKL (3103)
            let now = crate::daemon::runtime_policy::today_date_string();
            let lookback = crate::daemon::runtime_policy::default_lookback_days_for_period(period);
            let (begin, end) =
                crate::daemon::runtime_policy::history_kline_date_range(&now, lookback);
            let max_count = limit.min(1000) as i32;
            match self
                .client
                .request_history_kline(security.clone(), period, &begin, &end, max_count)
                .await
            {
                Ok(result) => {
                    let candles: Vec<crate::CandleView> = result.candles;
                    let get_result = crate::GetCandlesResult {
                        security: security.clone(),
                        period,
                        candles,
                        update_time: None,
                        freshness: result.freshness,
                    };
                    let mut inner = self.inner.lock().await;
                    inner
                        .candles_cache
                        .insert((security.clone(), period), get_result);
                }
                Err(err) => {
                    tracing::warn!(
                        ?security,
                        ?period,
                        error = %err,
                        "GetCandlesView cache miss fetch failed; returning explicit error status"
                    );
                    return CandlesView {
                        symbol: security,
                        period,
                        items: Vec::new(),
                        freshness: None,
                        status: crate::FeedDataStatus::Failed,
                    };
                }
            }
        }

        let inner = self.inner.lock().await;
        let requested = inner
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Kline { period });
        let candles = inner.candles_cache.get(&(security.clone(), period));
        candles_view(security, period, candles, requested, limit)
    }

    #[doc(hidden)]
    pub async fn update_timeline_snapshot(&self, result: GetTimelineResult) {
        self.inner
            .lock()
            .await
            .timeline_cache
            .insert(result.security.clone(), result);
    }

    async fn refresh_timeline_cache_if_missing(&self, security: &Security) {
        {
            let inner = self.inner.lock().await;
            if inner.timeline_cache.contains_key(security) {
                return;
            }
        }

        match self.client.get_timeline(security.clone()).await {
            Ok(result) => {
                let mut inner = self.inner.lock().await;
                inner.timeline_cache.insert(result.security.clone(), result);
            }
            Err(err) => {
                tracing::warn!(
                    ?security,
                    error = %err,
                    "Timeline cache refresh failed during EnsureSymbolFeeds"
                );
            }
        }
    }

    pub async fn timeline_view(&self, security: Security) -> TimelineView {
        let inner = self.inner.lock().await;
        let requested = inner
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Timeline);
        let timeline = inner.timeline_cache.get(&security);
        timeline_view(security, timeline, requested)
    }

    pub async fn modify_configured_watchlist(
        &self,
        group_name: &str,
        op: WatchlistModifyOp,
        securities: Vec<Security>,
    ) -> Result<WatchlistSnapshot, MooError> {
        let (groups, max_groups, mode) = {
            let inner = self.inner.lock().await;
            (
                inner.watchlist_groups.clone(),
                inner.watchlist_max_groups,
                inner.watchlist_bootstrap_mode.clone(),
            )
        };
        self.modify_watchlist(group_name, op, securities, &groups, max_groups, mode)
            .await
    }

    pub async fn modify_watchlist(
        &self,
        group_name: &str,
        op: WatchlistModifyOp,
        securities: Vec<Security>,
        _groups: &WatchlistGroupSelection,
        _max_groups: usize,
        _mode: WatchlistBootstrapMode,
    ) -> Result<WatchlistSnapshot, MooError> {
        if !self.inner.lock().await.enable_watchlist_write {
            return Err(MooError::InvalidConfig(
                "MOO_ENABLE_WATCHLIST_WRITE is false; refusing to modify server-side watchlist"
                    .to_string(),
            ));
        }
        modify_watchlist(self.client.as_ref(), group_name, op, securities).await?;
        self.refresh_watchlist_runtime().await?;
        Ok(self.watchlist_snapshot().await)
    }

    pub async fn validate_configured_custom_group(
        &self,
        group_name: &str,
    ) -> Result<WatchlistGroup, MooError> {
        self.validate_custom_group_cached(group_name, false).await
    }

    pub async fn list_configured_custom_groups(&self) -> Result<Vec<WatchlistGroup>, MooError> {
        self.list_custom_groups_cached(false).await
    }

    pub async fn get_configured_custom_group_symbols(
        &self,
        group_name: &str,
    ) -> Result<Vec<WatchlistItem>, MooError> {
        get_custom_group_symbols(self.client.as_ref(), group_name).await
    }

    pub async fn add_symbols_to_configured_custom_group(
        &self,
        group_name: &str,
        symbols: Vec<Security>,
    ) -> Result<CustomGroupMutationResult, MooError> {
        if !self.inner.lock().await.enable_watchlist_write {
            return Err(MooError::InvalidConfig(
                "MOO_ENABLE_WATCHLIST_WRITE is false; refusing to modify server-side watchlist"
                    .to_string(),
            ));
        }
        let result = add_symbols_to_custom_group(self.client.as_ref(), group_name, symbols).await?;
        // Refresh internal watchlist snapshot and run market-state-gated refresh
        self.refresh_watchlist_runtime().await?;
        Ok(result)
    }

    pub async fn remove_symbols_from_configured_custom_group(
        &self,
        group_name: &str,
        symbols: Vec<Security>,
    ) -> Result<CustomGroupMutationResult, MooError> {
        if !self.inner.lock().await.enable_watchlist_write {
            return Err(MooError::InvalidConfig(
                "MOO_ENABLE_WATCHLIST_WRITE is false; refusing to modify server-side watchlist"
                    .to_string(),
            ));
        }
        let result =
            remove_symbols_from_custom_group(self.client.as_ref(), group_name, symbols).await?;
        // Refresh internal watchlist snapshot and run market-state-gated refresh
        self.refresh_watchlist_runtime().await?;
        Ok(result)
    }

    pub async fn set_configured_custom_group_symbols(
        &self,
        group_name: &str,
        symbols: Vec<Security>,
    ) -> Result<CustomGroupSetResult, MooError> {
        if !self.inner.lock().await.enable_watchlist_write {
            return Err(MooError::InvalidConfig(
                "MOO_ENABLE_WATCHLIST_WRITE is false; refusing to modify server-side watchlist"
                    .to_string(),
            ));
        }
        self.validate_custom_group_cached(group_name, false).await?;
        set_custom_group_symbols_without_validation(self.client.as_ref(), group_name, symbols).await
    }

    pub async fn restore_global_subscriptions(
        &self,
        interests: Vec<(Security, SubType)>,
    ) -> Result<(), MooError> {
        let mut real_subs = Vec::new();
        {
            let mut inner = self.inner.lock().await;
            for (security, sub_type) in &interests {
                let key = SubscriptionKey::new(security.clone(), *sub_type);
                if let Some(handle) = inner.pending_unsubscribes.remove(&key) {
                    handle.abort();
                }
                if !inner.table.is_interested(security, *sub_type)
                    && inner.restored_subscriptions.insert(key.clone())
                {
                    inner.subscribed_at.insert(key, Instant::now());
                    real_subs.push((security.clone(), *sub_type));
                }
            }
        }
        for (security, sub_type) in real_subs {
            self.client
                .subscribe(vec![security], vec![sub_type])
                .await?;
            self.inner.lock().await.stats.opend_subscribe_requests += 1;
            // Label as persisted intent when called from startup restore path
            // (called during startup feed acquisition with StartupAuto,
            //  during runtime refresh with RuntimeRefreshAuto,
            //  and during initial persisted subscription restore with PersistedIntent)
        }
        Ok(())
    }

    pub async fn unsubscribe(
        &self,
        subscriber_id: SubscriberId,
        security: &Security,
        sub_type: SubType,
    ) -> Result<(), MooError> {
        let key = SubscriptionKey::new(security.clone(), sub_type);
        let restored = self
            .inner
            .lock()
            .await
            .restored_subscriptions
            .contains(&key);
        let became_empty = self
            .remove_interest(subscriber_id, security, sub_type)
            .await?;
        if became_empty && !restored {
            self.schedule_or_run_unsubscribe(key).await;
        }
        self.persist_current_subscriptions().await
    }

    pub async fn remove_subscriber(&self, subscriber_id: SubscriberId) -> Result<(), MooError> {
        // Clean up feed leases owned by this subscriber
        {
            let mut inner = self.inner.lock().await;
            let released = inner
                .feed_leases
                .release_all_for_owner(FeedLeaseOwner(subscriber_id));
            for (security, feed) in released {
                if feed == MarketDataFeed::BasicQuote {
                    if inner
                        .feed_leases
                        .has_active_lease(&security, &MarketDataFeed::BasicQuote)
                    {
                        inner.basic_quote_partial_released.insert(security.clone());
                    } else {
                        inner.basic_quote_partial_released.remove(&security);
                        inner.basic_quote_final_released.insert(security.clone());
                        if inner.basic_quote_opend_subscribed.contains(&security) {
                            let due_at = Instant::now() + self.basic_quote_unsub_delay;
                            inner
                                .basic_quote_pending_unsubscribes
                                .insert(security.clone(), due_at);
                            tracing::debug!(
                                ?security,
                                delay_ms = self.basic_quote_unsub_delay.as_millis(),
                                "scheduled BasicQuote delayed unsubscribe after subscriber disconnect"
                            );
                        }
                    }
                }
                if feed == MarketDataFeed::OrderBook {
                    if inner
                        .feed_leases
                        .has_active_lease(&security, &MarketDataFeed::OrderBook)
                    {
                        inner.order_book_partial_released.insert(security.clone());
                    } else {
                        inner.order_book_partial_released.remove(&security);
                        inner.order_book_final_released.insert(security.clone());
                        if inner.order_book_opend_subscribed.contains(&security) {
                            let due_at = Instant::now() + self.order_book_unsub_delay;
                            inner
                                .order_book_pending_unsubscribes
                                .insert(security.clone(), due_at);
                            tracing::debug!(
                                ?security,
                                delay_ms = self.order_book_unsub_delay.as_millis(),
                                "scheduled OrderBook delayed unsubscribe after subscriber disconnect"
                            );
                        }
                    }
                }
                if feed == MarketDataFeed::Ticker {
                    if inner
                        .feed_leases
                        .has_active_lease(&security, &MarketDataFeed::Ticker)
                    {
                        inner.ticker_partial_released.insert(security.clone());
                    } else {
                        inner.ticker_partial_released.remove(&security);
                        inner.ticker_final_released.insert(security.clone());
                        if inner.ticker_opend_subscribed.contains(&security) {
                            let due_at = Instant::now() + self.ticker_unsub_delay;
                            inner
                                .ticker_pending_unsubscribes
                                .insert(security.clone(), due_at);
                            tracing::debug!(
                                ?security,
                                delay_ms = self.ticker_unsub_delay.as_millis(),
                                "scheduled Ticker delayed unsubscribe after subscriber disconnect"
                            );
                        }
                    }
                }
                if feed == MarketDataFeed::Timeline {
                    if inner
                        .feed_leases
                        .has_active_lease(&security, &MarketDataFeed::Timeline)
                    {
                        // other owners remain
                    } else {
                        inner.timeline_pending_unsubscribes.remove(&security);
                        if inner.timeline_opend_subscribed.contains(&security) {
                            let due_at = Instant::now() + self.timeline_unsub_delay;
                            inner
                                .timeline_pending_unsubscribes
                                .insert(security.clone(), due_at);
                            tracing::debug!(
                                ?security,
                                delay_ms = self.timeline_unsub_delay.as_millis(),
                                "scheduled Timeline delayed unsubscribe after subscriber disconnect"
                            );
                        }
                    }
                }
                if let MarketDataFeed::Kline { period } = feed {
                    let key = (security.clone(), period);
                    if inner
                        .feed_leases
                        .has_active_lease(&security, &MarketDataFeed::Kline { period })
                    {
                        // other owners remain
                    } else {
                        inner.kline_pending_unsubscribes.remove(&key);
                        if inner.kline_opend_subscribed.contains(&key) {
                            let due_at = Instant::now() + self.kline_unsub_delay;
                            inner.kline_pending_unsubscribes.insert(key, due_at);
                            tracing::debug!(
                                ?security,
                                ?period,
                                delay_ms = self.kline_unsub_delay.as_millis(),
                                "scheduled Kline delayed unsubscribe after subscriber disconnect"
                            );
                        }
                    }
                }
            }
        }
        let emptied = {
            let mut inner = self.inner.lock().await;
            inner.subscriber_senders.remove(&subscriber_id);
            inner.table.remove_all_for_subscriber(subscriber_id)
        };
        for key in emptied {
            if !self
                .inner
                .lock()
                .await
                .restored_subscriptions
                .contains(&key)
            {
                self.schedule_or_run_unsubscribe(key).await;
            }
        }
        self.persist_current_subscriptions().await
    }

    async fn remove_interest(
        &self,
        subscriber_id: SubscriberId,
        security: &Security,
        sub_type: SubType,
    ) -> Result<bool, MooError> {
        let mut inner = self.inner.lock().await;
        Ok(inner
            .table
            .remove_interest(subscriber_id, security, sub_type))
    }

    async fn schedule_or_run_unsubscribe(&self, key: SubscriptionKey) {
        let elapsed = {
            let inner = self.inner.lock().await;
            inner
                .subscribed_at
                .get(&key)
                .map(Instant::elapsed)
                .unwrap_or(self.min_subscription_duration)
        };
        let delay = self.min_subscription_duration.saturating_sub(elapsed);
        if delay.is_zero() {
            spawn_delayed_unsubscribe(
                Arc::clone(&self.client),
                Arc::clone(&self.inner),
                key,
                Duration::ZERO,
            )
            .await;
        } else {
            let handle = spawn_delayed_unsubscribe(
                Arc::clone(&self.client),
                Arc::clone(&self.inner),
                key.clone(),
                delay,
            )
            .await;
            self.inner
                .lock()
                .await
                .pending_unsubscribes
                .insert(key, handle);
        }
    }

    pub async fn snapshot(&self, security: &Security) -> Option<BasicQuote> {
        self.inner.lock().await.snapshots.get(security).cloned()
    }

    pub async fn update_snapshot(&self, quote: BasicQuote) {
        self.inner.lock().await.snapshots.update(quote);
    }

    pub async fn get_snapshot(
        &self,
        securities: Vec<Security>,
    ) -> Result<Vec<GetSnapshotResult>, MooError> {
        let (mut results, misses) = {
            let inner = self.inner.lock().await;
            split_cache_hits(&inner.snapshots, securities)
        };

        if !misses.is_empty() {
            self.inner.lock().await.stats.opend_get_basic_quote_requests += 1;
            results.extend(fetch_misses(self.client.as_ref(), misses).await?);
        }

        Ok(results)
    }

    /// Read-only aggregate market-data view.
    /// Returns per-symbol snapshot + candles for requested periods.
    /// Does not mutate subscription state, feed ownership, or refresh state.
    pub async fn get_market_data_view(
        &self,
        symbols: Vec<crate::Security>,
        periods: Vec<crate::KlinePeriod>,
    ) -> crate::MarketDataView {
        use crate::daemon::runtime_policy::{
            MarketSessionDecisionSource, MarketSessionState, OpenDMarketSessionProvider,
        };
        use crate::GetSnapshotSource;
        let mut results = Vec::with_capacity(symbols.len());

        let session_provider = OpenDMarketSessionProvider::new(
            Arc::clone(&self.client),
            crate::daemon::runtime_policy::MarketSessionPolicy::default(),
        );
        let session_decisions = session_provider.decide_for_symbols(&symbols).await;

        for (index, sym) in symbols.iter().enumerate() {
            let mut errors: Vec<crate::MarketDataViewError> = Vec::new();
            let mut snapshot: Option<crate::BasicQuote> = None;
            let mut snapshot_source: Option<GetSnapshotSource> = None;
            let mut quote_source: Option<crate::MarketDataQuoteSource> = None;
            let mut quote_time: Option<String> = None;
            let mut market_snapshot: Option<crate::MarketSnapshotQuote> = None;
            let mut fallback_source: Option<crate::MarketDataFallbackSource> = None;
            let mut fallback_reason: Option<String> = None;
            let mut fallback_time: Option<String> = None;

            // Snapshot
            match self.get_snapshot(vec![sym.clone()]).await {
                Ok(mut snap_results) => {
                    if let Some(entry) = snap_results.pop() {
                        if let Some(quote) = entry.quote {
                            snapshot = Some(quote);
                        }
                        // Always expose the source, even if quote is None
                        snapshot_source = Some(entry.source);
                        if snapshot.is_none() {
                            errors.push(crate::MarketDataViewError {
                                scope: crate::MarketDataViewErrorScope::Snapshot,
                                message: "snapshot returned empty quote".into(),
                            });
                        }
                    } else {
                        errors.push(crate::MarketDataViewError {
                            scope: crate::MarketDataViewErrorScope::Snapshot,
                            message: "no snapshot result".into(),
                        });
                    }
                }
                Err(e) => {
                    errors.push(crate::MarketDataViewError {
                        scope: crate::MarketDataViewErrorScope::Snapshot,
                        message: format!("snapshot error: {e}"),
                    });
                }
            }

            // Candles
            let mut candles: Vec<crate::CandlesView> = Vec::new();
            let mut attempted_periods = Vec::new();
            for period in &periods {
                let cv = self.candles_view(sym.clone(), *period, 100).await;
                attempted_periods.push((*period, cv.items.is_empty()));
                match cv.status {
                    crate::FeedDataStatus::Live
                    | crate::FeedDataStatus::SubscribedNoData
                    | crate::FeedDataStatus::Stale => {
                        candles.push(cv);
                    }
                    _ => {
                        errors.push(crate::MarketDataViewError {
                            scope: crate::MarketDataViewErrorScope::Candle(*period),
                            message: format!("candle fetch failed: {:?}", cv.status),
                        });
                    }
                }
            }

            let mut quote_display = snapshot
                .as_ref()
                .and_then(crate::daemon::service::market_data_quote_display);
            if quote_display
                .as_ref()
                .and_then(|q| q.last.as_ref())
                .is_some()
            {
                quote_source = Some(crate::MarketDataQuoteSource::BasicQuote);
                quote_time = snapshot.as_ref().and_then(|quote| {
                    quote
                        .update_time
                        .clone()
                        .or_else(|| quote.update_timestamp.map(|ts| ts.to_string()))
                });
            }

            if quote_source.is_none() {
                match self.client.get_market_snapshot(vec![sym.clone()]).await {
                    Ok(mut snapshot_results) => {
                        if let Some(result) = snapshot_results.pop() {
                            if let Some(quote) = result.quote {
                                if market_snapshot_is_usable(&quote) {
                                    quote_display = market_snapshot_quote_display(&quote);
                                    quote_source =
                                        Some(crate::MarketDataQuoteSource::MarketSnapshot);
                                    quote_time = quote.update_time.clone();
                                    market_snapshot = Some(quote);
                                } else {
                                    market_snapshot = Some(quote);
                                    errors.push(crate::MarketDataViewError {
                                        scope: crate::MarketDataViewErrorScope::Snapshot,
                                        message: "snapshot_quote_unusable".to_string(),
                                    });
                                }
                            } else {
                                errors.push(crate::MarketDataViewError {
                                    scope: crate::MarketDataViewErrorScope::Snapshot,
                                    message: "snapshot_quote_empty".to_string(),
                                });
                            }
                        } else {
                            errors.push(crate::MarketDataViewError {
                                scope: crate::MarketDataViewErrorScope::Snapshot,
                                message: "snapshot_quote_empty: no result".to_string(),
                            });
                        }
                    }
                    Err(error) => {
                        errors.push(crate::MarketDataViewError {
                            scope: crate::MarketDataViewErrorScope::Snapshot,
                            message: format!("snapshot_quote_failed: {error}"),
                        });
                    }
                }
            }

            let has_usable_candles = candles.iter().any(|view| !view.items.is_empty());
            let has_usable_quote = quote_display
                .as_ref()
                .and_then(|q| q.last.as_ref())
                .is_some();
            if !has_usable_quote && !has_usable_candles {
                let decision = session_decisions.get(index);
                let session_state = decision
                    .map(|decision| decision.decision.state)
                    .unwrap_or(MarketSessionState::Unknown);
                if matches!(
                    session_state,
                    MarketSessionState::Closed | MarketSessionState::Unknown
                ) {
                    let daily = self
                        .candles_view(sym.clone(), crate::KlinePeriod::Day, 8)
                        .await;
                    let reason_prefix = match session_state {
                        MarketSessionState::Closed => "market_closed_snapshot_empty",
                        MarketSessionState::Unknown => "market_state_unknown_snapshot_empty",
                        MarketSessionState::Open => "market_open",
                    };
                    let source_label = decision
                        .map(|decision| format!("{:?}", decision.source))
                        .unwrap_or_else(|| format!("{:?}", MarketSessionDecisionSource::Unknown));
                    match select_previous_trading_day_fallback_bar(
                        &daily.items,
                        current_unix_secs(),
                    ) {
                        Ok(selection) => {
                            if let Some(display) = previous_trading_day_quote_display(
                                &selection.selected,
                                selection.previous.as_ref(),
                            ) {
                                quote_display = Some(display);
                                quote_source = None;
                                quote_time = None;
                                fallback_source = Some(
                                    crate::MarketDataFallbackSource::PreviousTradingDayHistory,
                                );
                                fallback_time = Some(selection.selected.time.clone());
                                fallback_reason = Some(format!(
                                    "fallback=previous_trading_day fallback_reason={reason_prefix} market_state={session_state:?} source={source_label} selected_bar={} latest_allowed_bar={}",
                                    selection.selected.time, selection.latest_allowed_date
                                ));
                                errors.retain(|error| {
                                    !matches!(
                                        error.scope,
                                        crate::MarketDataViewErrorScope::Candle(_)
                                    ) || !error.message.contains("NotRequested")
                                });
                                for (period, empty) in attempted_periods.iter().copied() {
                                    if empty {
                                        errors.push(crate::MarketDataViewError {
                                            scope: crate::MarketDataViewErrorScope::Candle(period),
                                            message: "closed market: intraday previous-session fallback not implemented".to_string(),
                                        });
                                    }
                                }
                                errors.push(crate::MarketDataViewError {
                                    scope: crate::MarketDataViewErrorScope::Snapshot,
                                    message: if selection.previous.is_some() {
                                        format!(
                                            "previous trading day fallback: selected_bar={} close and change from daily history",
                                            selection.selected.time
                                        )
                                    } else {
                                        format!(
                                            "previous trading day fallback: selected_bar={} close only",
                                            selection.selected.time
                                        )
                                    },
                                });
                            } else {
                                fallback_reason = Some(format!(
                                    "fallback=previous_trading_day fallback_reason={reason_prefix} market_state={session_state:?} source={source_label} selected_bar={} invalid_close",
                                    selection.selected.time
                                ));
                                errors.retain(|error| {
                                    !matches!(
                                        error.scope,
                                        crate::MarketDataViewErrorScope::Candle(_)
                                    ) || !error.message.contains("NotRequested")
                                });
                                errors.push(crate::MarketDataViewError {
                                    scope: crate::MarketDataViewErrorScope::Snapshot,
                                    message: format!(
                                        "previous trading day fallback: selected_bar={} invalid close",
                                        selection.selected.time
                                    ),
                                });
                            }
                        }
                        Err(reason) => {
                            fallback_reason = Some(format!(
                                "fallback=previous_trading_day fallback_reason={reason_prefix} market_state={session_state:?} source={source_label} {reason}"
                            ));
                            errors.retain(|error| {
                                !matches!(error.scope, crate::MarketDataViewErrorScope::Candle(_))
                                    || !error.message.contains("NotRequested")
                            });
                            errors.push(crate::MarketDataViewError {
                                scope: crate::MarketDataViewErrorScope::Snapshot,
                                message: format!("previous trading day fallback: {reason}"),
                            });
                            for (period, empty) in attempted_periods.iter().copied() {
                                if empty {
                                    errors.push(crate::MarketDataViewError {
                                        scope: crate::MarketDataViewErrorScope::Candle(period),
                                        message: "closed market: intraday previous-session fallback not implemented".to_string(),
                                    });
                                }
                            }
                        }
                    }
                }
            }

            results.push(crate::MarketDataViewEntry {
                security: sym.clone(),
                snapshot,
                snapshot_source,
                quote_display,
                quote_source,
                quote_time,
                market_snapshot,
                fallback_source,
                fallback_reason,
                fallback_time,
                candles,
                errors,
            });
        }

        crate::MarketDataView { results }
    }

    /// Read-only watchlist-group summary view.
    /// Reads current daemon watchlist snapshot only.
    /// Does not call OpenD, refresh the watchlist, or mutate daemon state.
    pub async fn get_watchlist_groups(&self) -> crate::WatchlistGroupsView {
        use std::collections::HashSet;

        let snapshot = self.watchlist_snapshot().await;
        let total_symbols = snapshot.items.len();
        let deduped_symbols = snapshot
            .items
            .iter()
            .map(|item| item.security.clone())
            .collect::<HashSet<_>>()
            .len();

        let group_metadata_available =
            !matches!(snapshot.source, crate::WatchlistSource::Unavailable)
                && snapshot.load_status != crate::WatchlistLoadStatus::Failed;

        let groups = snapshot
            .groups
            .iter()
            .map(|group| {
                let symbol_count = snapshot
                    .items
                    .iter()
                    .filter(|item| item.groups.iter().any(|name| name == &group.name))
                    .map(|item| item.security.clone())
                    .collect::<HashSet<_>>()
                    .len();

                crate::WatchlistGroupSummary {
                    name: group.name.clone(),
                    symbol_count,
                }
            })
            .collect::<Vec<_>>();

        crate::WatchlistGroupsView {
            diagnostics: crate::WatchlistGroupsDiagnostics {
                source: crate::WatchlistGroupsSource::CurrentDaemonWatchlistSnapshot,
                total_groups: groups.len(),
                total_symbols,
                deduped_symbols,
                group_metadata_available,
            },
            groups,
        }
    }

    /// Watchlist-derived market-data view.
    /// Reads symbols from current daemon watchlist/custom group snapshot (no OpenD refresh).
    /// If `group_name` is None, returns data for all watchlist symbols.
    /// If `group_name` is Some(name), returns data only for that group.
    /// Delegates to `get_market_data_view()` for per-symbol snapshot + candles.
    pub async fn get_watchlist_market_data_view(
        &self,
        group_name: Option<String>,
        periods: Vec<crate::KlinePeriod>,
    ) -> crate::WatchlistMarketDataView {
        // Read current watchlist snapshot
        let snapshot = self.watchlist_snapshot().await;
        let group_found = match group_name {
            Some(ref name) => snapshot
                .items
                .iter()
                .any(|item| item.groups.iter().any(|g| g == name)),
            None => true,
        };
        let candidates: Vec<crate::Security> = if let Some(ref name) = group_name {
            snapshot
                .items
                .iter()
                .filter(|item| item.groups.iter().any(|g| g == name))
                .map(|item| item.security.clone())
                .collect()
        } else {
            snapshot
                .items
                .iter()
                .map(|item| item.security.clone())
                .collect()
        };

        let total_candidates = candidates.len();

        // Dedup by full Security identity
        let deduped: std::collections::HashSet<crate::Security> = candidates.into_iter().collect();
        let deduped_symbols = deduped.len();
        let symbols: Vec<crate::Security> = deduped.into_iter().collect();

        // Delegate to existing market-data view
        let market_view = self.get_market_data_view(symbols, periods).await;

        crate::WatchlistMarketDataView {
            symbol_count: market_view.results.len(),
            view: market_view,
            diagnostics: crate::WatchlistMarketDataViewDiagnostics {
                watchlist_source:
                    crate::WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
                group_name,
                group_found,
                total_candidates,
                deduped_symbols,
            },
        }
    }

    pub async fn subscribers_for(
        &self,
        security: &Security,
        sub_type: SubType,
    ) -> Vec<SubscriberId> {
        self.inner
            .lock()
            .await
            .table
            .subscribers_for(security, sub_type)
    }

    pub async fn stats(&self) -> DaemonStats {
        self.inner.lock().await.stats.clone()
    }

    pub async fn pending_unsubscribe_count(&self) -> usize {
        self.inner.lock().await.pending_unsubscribes.len()
    }

    pub async fn persisted_entries(&self) -> Vec<PersistedSubscription> {
        let inner = self.inner.lock().await;
        union_subscription_keys(&inner)
            .into_iter()
            .map(|key| PersistedSubscription {
                security: key.security,
                sub_type: key.sub_type,
            })
            .collect()
    }

    pub async fn subscriber_count(&self) -> usize {
        self.inner.lock().await.subscriber_senders.len()
    }

    pub async fn subscription_count(&self) -> usize {
        let inner = self.inner.lock().await;
        union_subscription_keys(&inner).len()
    }

    pub async fn status(&self) -> crate::daemon::DaemonStatus {
        let inner = self.inner.lock().await;
        crate::daemon::DaemonStatus {
            stats: inner.stats.clone(),
            subscriber_count: inner.subscriber_senders.len(),
            subscription_count: union_subscription_keys(&inner).len(),
            pending_unsubscribe_count: inner.pending_unsubscribes.len(),
            basic_quote_policy: basic_quote_policy_stats_from_inner(&inner),
            order_book_policy: order_book_policy_stats_from_inner(&inner),
            ticker_policy: ticker_policy_stats_from_inner(&inner),
            kline_policy: kline_policy_stats_from_inner(&inner),
            timeline_policy: timeline_policy_stats_from_inner(&inner),
            startup_feed: inner.startup_feed_result.clone(),
            diagnostics: inner.diagnostics.clone(),
            last_refresh: inner.last_refresh.clone(),
        }
    }

    pub async fn persist_current_subscriptions(&self) -> Result<(), MooError> {
        let entries = {
            let inner = self.inner.lock().await;
            union_subscription_keys(&inner)
                .into_iter()
                .map(|key| PersistedSubscription {
                    security: key.security,
                    sub_type: key.sub_type,
                })
                .collect::<Vec<_>>()
        };
        persistence::write_subscriptions(&self.persistence_path, &entries)
    }

    pub fn load_persisted_subscriptions(
        path: impl AsRef<std::path::Path>,
    ) -> Result<Vec<PersistedSubscription>, MooError> {
        persistence::read_subscriptions(path)
    }
}

fn union_subscription_keys(inner: &Inner) -> HashSet<SubscriptionKey> {
    let mut keys = inner.table.keys().into_iter().collect::<HashSet<_>>();
    keys.extend(inner.restored_subscriptions.iter().cloned());
    keys
}

fn basic_quote_policy_stats_from_inner(inner: &Inner) -> BasicQuotePolicyStats {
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

fn order_book_policy_stats_from_inner(inner: &Inner) -> OrderBookPolicyStats {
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

fn ticker_policy_stats_from_inner(inner: &Inner) -> TickerPolicyStats {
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

fn kline_policy_stats_from_inner(inner: &Inner) -> KlinePolicyStats {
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

fn timeline_policy_stats_from_inner(inner: &Inner) -> TimelinePolicyStats {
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

impl FanoutState for Inner {
    fn route_timeline(&mut self, result: GetTimelineResult) {
        let security = result.security.clone();
        self.timeline_cache.insert(security.clone(), result);

        if self
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Timeline)
        {
            let tl_view = timeline_view(security.clone(), self.timeline_cache.get(&security), true);
            let _ = self
                .event_broadcast
                .send(IpcEvent::TimelineViewUpdated(tl_view));
        }
    }

    fn route_kline(&mut self, result: GetCandlesResult) {
        let key = (result.security.clone(), result.period);
        self.candles_cache.insert(key.clone(), result);

        if self
            .feed_leases
            .has_active_lease(&key.0, &MarketDataFeed::Kline { period: key.1 })
        {
            let cv = candles_view(
                key.0.clone(),
                key.1,
                self.candles_cache.get(&key),
                true,
                1000,
            );
            let _ = self.event_broadcast.send(IpcEvent::CandlesViewUpdated(cv));
        }
    }

    fn route_ticker(&mut self, result: GetTickerResult) {
        let security = result.security.clone();
        self.ticker_cache.insert(security.clone(), result);

        if self
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Ticker)
        {
            let tk_view = ticker_view(
                security.clone(),
                self.ticker_cache.get(&security),
                true,
                500,
            );
            let _ = self
                .event_broadcast
                .send(IpcEvent::TickerViewUpdated(tk_view));
        }
    }

    fn route_order_book(&mut self, snapshot: OrderBookSnapshot) {
        let security = snapshot.symbol.clone();
        self.order_books.insert(security.clone(), snapshot);

        if self
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::OrderBook)
        {
            let ob_view = order_book_view(
                security.clone(),
                self.order_books.get(&security).cloned(),
                true,
            );
            let _ = self
                .event_broadcast
                .send(IpcEvent::OrderBookViewUpdated(ob_view));
        }
    }

    fn route_basic_quote(&mut self, quote: BasicQuote) -> Vec<mpsc::Sender<DaemonEvent>> {
        let security = quote.security.clone();
        self.snapshots.update(quote);

        // Emit IpcEvent::SymbolViewUpdated for symbols with active BasicQuote GUI lease
        if self
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::BasicQuote)
        {
            let view = symbol_view(
                security.clone(),
                self.snapshots.get(&security).cloned(),
                self.order_books.contains_key(&security),
                self.ticker_cache.contains_key(&security),
                self.timeline_cache.contains_key(&security),
                |feed| self.feed_leases.has_active_lease(&security, feed),
            );
            let _ = self.event_broadcast.send(IpcEvent::SymbolViewUpdated(view));
        }

        self.table
            .subscribers_for(&security, SubType::Basic)
            .into_iter()
            .filter_map(|id| self.subscriber_senders.get(&id).cloned())
            .collect()
    }
}

async fn spawn_delayed_unsubscribe(
    client: Arc<dyn DaemonQuoteClient>,
    inner: Arc<Mutex<Inner>>,
    key: SubscriptionKey,
    delay: Duration,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        {
            let inner = inner.lock().await;
            if inner.table.is_interested(&key.security, key.sub_type) {
                return;
            }
        }
        match client
            .unsubscribe(vec![key.security.clone()], vec![key.sub_type])
            .await
        {
            Ok(()) => {
                let mut inner = inner.lock().await;
                inner.pending_unsubscribes.remove(&key);
                inner.subscribed_at.remove(&key);
                inner.stats.opend_unsubscribe_requests += 1;
            }
            Err(err) => {
                tracing::warn!(error = %err, ?key, "OpenD unsubscribe failed");
            }
        }
    })
}

pub use crate::daemon::persistence::{read_subscriptions, write_subscriptions};

#[cfg(test)]
mod previous_trading_day_fallback_tests {
    use super::*;

    fn daily(time: &str, close: &str) -> crate::CandleView {
        crate::CandleView {
            time: time.to_string(),
            open: close.to_string(),
            high: close.to_string(),
            low: close.to_string(),
            close: close.to_string(),
            volume: 1,
            turnover: None,
        }
    }

    #[test]
    fn latest_completed_us_daily_bar_date_handles_weekend_prior_friday() {
        // Saturday 2026-06-27 10:00 ET.
        assert_eq!(
            latest_completed_us_daily_bar_date(1_782_572_400),
            "2026-06-26"
        );
    }

    #[test]
    fn latest_completed_us_daily_bar_date_handles_weekday_preopen_prior_weekday() {
        // Monday 2026-06-29 07:00 ET.
        assert_eq!(
            latest_completed_us_daily_bar_date(1_782_734_400),
            "2026-06-26"
        );
    }

    #[test]
    fn latest_completed_us_daily_bar_date_handles_weekday_postclose_today() {
        // Monday 2026-06-29 17:00 ET.
        assert_eq!(
            latest_completed_us_daily_bar_date(1_782_770_400),
            "2026-06-29"
        );
    }

    #[test]
    fn selects_latest_eligible_bar_from_out_of_order_daily_bars() {
        let bars = vec![
            daily("2026-06-26", "102.000000"),
            daily("2026-06-24", "99.000000"),
            daily("2026-06-25", "100.000000"),
        ];
        let selection =
            select_previous_trading_day_fallback_bar(&bars, 1_782_572_400).expect("selection");
        assert_eq!(selection.selected.time, "2026-06-26");
        assert_eq!(selection.previous.expect("previous").time, "2026-06-25");
    }

    #[test]
    fn excludes_unfinished_today_bar_before_open() {
        let bars = vec![
            daily("2026-06-26", "102.000000"),
            daily("2026-06-29", "999.000000"),
        ];
        let selection =
            select_previous_trading_day_fallback_bar(&bars, 1_782_734_400).expect("selection");
        assert_eq!(selection.selected.time, "2026-06-26");
        assert!(selection.previous.is_none());
    }

    #[test]
    fn allows_today_bar_after_close() {
        let bars = vec![
            daily("2026-06-26", "102.000000"),
            daily("2026-06-29", "105.000000"),
        ];
        let selection =
            select_previous_trading_day_fallback_bar(&bars, 1_782_770_400).expect("selection");
        assert_eq!(selection.selected.time, "2026-06-29");
        assert_eq!(selection.previous.expect("previous").time, "2026-06-26");
    }

    #[test]
    fn unparsable_daily_bar_time_is_explicitly_rejected() {
        let err = select_previous_trading_day_fallback_bar(
            &[daily("not-a-date", "102.000000")],
            1_782_572_400,
        )
        .expect_err("unparseable date should fail");
        assert!(err.contains("fallback_date_unverified"));
        assert!(err.contains("not-a-date"));
    }

    #[test]
    fn quote_display_uses_selected_and_previous_eligible_closes() {
        let selected = daily("2026-06-26", "102.000000");
        let previous = daily("2026-06-25", "100.000000");
        let display =
            previous_trading_day_quote_display(&selected, Some(&previous)).expect("display");
        assert_eq!(display.last.as_deref(), Some("102.000000"));
        assert_eq!(display.change.as_deref(), Some("2.000000"));
        assert_eq!(display.change_rate.as_deref(), Some("2.000000"));
    }

    #[test]
    fn quote_display_with_one_eligible_bar_leaves_change_absent() {
        let selected = daily("2026-06-26", "102.000000");
        let display = previous_trading_day_quote_display(&selected, None).expect("display");
        assert_eq!(display.last.as_deref(), Some("102.000000"));
        assert_eq!(display.change, None);
        assert_eq!(display.change_rate, None);
    }
}
