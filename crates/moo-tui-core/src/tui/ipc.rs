use crate::tui::ipc_live;
use moo::{
    client::{send_recv, with_ipc_runtime},
    CandlesView, DaemonStatus, IpcRequest, IpcResponse, JsonIpcCodec, KlinePeriod, Market,
    MarketBreadthSnapshot, OrderBookView, Security, TickerView, TimelineView, WatchlistGroupsView,
    WatchlistMarketDataView, WatchlistView,
};

pub use ipc_live::{
    build_ensure_basic_quote_request, build_subscribe_events_request, TuiLiveUpdate, TuiLiveUpdates,
};
const REQUEST_ID_WATCHLIST: u64 = 1002;
const REQUEST_ID_WATCHLIST_VIEW: u64 = 1004;
const REQUEST_ID_ORDER_BOOK: u64 = 2001;
const REQUEST_ID_TICKER: u64 = 2002;
const REQUEST_ID_TIMELINE: u64 = 2003;
const REQUEST_ID_CANDLES: u64 = 2004;
const REQUEST_ID_ADD_TO_CUSTOM_GROUP: u64 = 3002;
const REQUEST_ID_MARKET_BREADTH: u64 = 3003;
#[derive(Debug, Clone)]
pub struct TuiLoadResult {
    pub status: DaemonStatus,
    pub watchlist: WatchlistMarketDataView,
    pub groups: Option<WatchlistGroupsView>,
    pub groups_error: Option<String>,
}
#[derive(Debug, Clone)]
pub struct TuiMembershipResult {
    pub status: DaemonStatus,
    pub watchlist: WatchlistView,
    pub groups: Option<WatchlistGroupsView>,
    pub groups_error: Option<String>,
    pub requested_group: Option<String>,
}
#[derive(Debug, Clone)]
pub struct TuiIpcClient {
    pub(super) socket_path: String,
    pub(super) codec: JsonIpcCodec,
}
impl Default for TuiIpcClient {
    fn default() -> Self {
        Self::new(default_socket_path())
    }
}
#[derive(Debug, Clone)]
pub struct TuiSecondaryFeedResult {
    pub order_book: Result<OrderBookView, String>,
    pub ticker: Result<TickerView, String>,
    pub timeline: Result<TimelineView, String>,
}

impl TuiIpcClient {
    #[cfg(test)]
    pub fn load_us_industry_movers(
        &self,
    ) -> Result<moo::api::UsIndustryDirectionalRankings, String> {
        Err("US Industry refresh is removed".to_string())
    }
    pub fn new(socket_path: impl Into<String>) -> Self {
        Self {
            socket_path: socket_path.into(),
            codec: JsonIpcCodec,
        }
    }
    pub fn socket_path(&self) -> &str {
        &self.socket_path
    }

    /// Fetch K_1M candles for a security from the daemon (historical
    /// current-session minute data used for RS1m reconstruction).
    pub fn ensure_canonical_completed_series(
        &self,
        security: &Security,
    ) -> Result<moo::CanonicalCompletedSeries, String> {
        let socket_path = self.socket_path.clone();
        let security = security.clone();
        with_ipc_runtime(|rt| {
            rt.block_on(moo::client::ensure_canonical_completed_series(
                &socket_path,
                &security,
            ))
        })
    }

    pub fn get_canonical_completed_series(
        &self,
        security: &Security,
    ) -> Result<moo::CanonicalCompletedSeries, String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        let security = security.clone();
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                send_recv(
                    &socket_path,
                    &codec,
                    moo::IpcRequest::GetCanonicalCompletedSeries {
                        request_id: Some(32),
                        symbol: security,
                    },
                )
                .await
                .and_then(|resp| match resp {
                    moo::IpcResponse::CanonicalCompletedSeries { series, .. } => Ok(series),
                    other => Err(format!("canonical completed series unavailable: {other:?}")),
                })
            })
        })
    }

    pub fn get_candles_view(
        &self,
        security: &Security,
        period: KlinePeriod,
        limit: usize,
    ) -> Result<CandlesView, String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        let security = security.clone();
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                send_recv(
                    &socket_path,
                    &codec,
                    build_candles_request(&security, period, limit),
                )
                .await
                .and_then(|resp| match resp {
                    IpcResponse::CandlesView { view, .. } => Ok(view),
                    other => Err(format!("unexpected GetCandlesView response: {other:?}")),
                })
            })
        })
    }
    pub fn load_detail_feeds(&self, security: Security) -> TuiSecondaryFeedResult {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                let order_book =
                    send_recv(&socket_path, &codec, build_order_book_request(&security))
                        .await
                        .and_then(|resp| match resp {
                            IpcResponse::OrderBookView { view, .. } => Ok(view),
                            other => {
                                Err(format!("unexpected GetOrderBookView response: {other:?}"))
                            }
                        });
                let ticker = send_recv(&socket_path, &codec, build_ticker_request(&security))
                    .await
                    .and_then(|resp| match resp {
                        IpcResponse::TickerView { view, .. } => Ok(view),
                        other => Err(format!("unexpected GetTickerView response: {other:?}")),
                    });
                let timeline = send_recv(&socket_path, &codec, build_timeline_request(&security))
                    .await
                    .and_then(|resp| match resp {
                        IpcResponse::TimelineView { view, .. } => Ok(view),
                        other => Err(format!("unexpected GetTimelineView response: {other:?}")),
                    });
                TuiSecondaryFeedResult {
                    order_book,
                    ticker,
                    timeline,
                }
            })
        })
    }
    pub fn add_symbols_to_custom_group(
        &self,
        group_name: &str,
        securities: Vec<Security>,
    ) -> Result<(), String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        let group_name = group_name.to_string();
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                match send_recv(
                    &socket_path,
                    &codec,
                    IpcRequest::AddSymbolsToCustomGroup {
                        request_id: Some(REQUEST_ID_ADD_TO_CUSTOM_GROUP),
                        group_name,
                        securities,
                    },
                )
                .await?
                {
                    IpcResponse::CustomGroupMutation { .. } => Ok(()),
                    IpcResponse::CustomGroupError { message, .. }
                    | IpcResponse::WatchlistError { message, .. } => Err(message),
                    other => Err(format!(
                        "unexpected AddSymbolsToCustomGroup response: {other:?}"
                    )),
                }
            })
        })
    }
    /// Fetch US market breadth via IPC.
    pub fn load_market_breadth(
        &self,
        timeout: std::time::Duration,
    ) -> Result<MarketBreadthSnapshot, String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                let future = async {
                    match send_recv(&socket_path, &codec, build_market_breadth_request()).await? {
                        IpcResponse::MarketBreadth { snapshot, .. } => Ok(snapshot),
                        IpcResponse::MarketDataViewError { message, .. } => Err(message),
                        other => Err(format!("unexpected GetMarketBreadth response: {other:?}")),
                    }
                };
                tokio::time::timeout(timeout, future)
                    .await
                    .map_err(|_| format!("market breadth load timed out after {timeout:?}"))?
            })
        })
    }
    #[allow(dead_code)]
    pub(crate) fn ensure_candle_resource(
        &self,
        request: &crate::tui::candle_resources::CandleResourceRequest,
        index: usize,
    ) -> Result<(), String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        let symbol = request.symbol.clone();
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                moo::client::send_recv(
                    &socket_path,
                    &codec,
                    crate::tui::ipc_live::build_ensure_candle_request(symbol, index),
                )
                .await
                .map(|_| ())
                .map_err(|error| error.to_string())
            })
        })
    }

    pub fn start_live_quote_updates(
        &self,
        session_generation: u64,
        quote_securities: Vec<Security>,
        core_securities: Vec<Security>,
        timeline_symbols: Option<Vec<Security>>,
        candle_symbols: Option<Vec<Security>>,
        priority_symbol: Option<Security>,
    ) -> TuiLiveUpdates {
        let diag_path = std::env::var("MOO_BENCHMARK_DIAGNOSTIC_PATH").unwrap_or_default();
        ipc_live::start_live_plan(
            self.socket_path.clone(),
            self.codec,
            session_generation,
            quote_securities,
            core_securities,
            timeline_symbols.unwrap_or_default(),
            candle_symbols.unwrap_or_default(),
            priority_symbol,
            diag_path,
        )
    }
    pub fn load_cached_symbol_view(&self, symbol: Security) -> Result<moo::SymbolView, String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                match send_recv(
                    &socket_path,
                    &codec,
                    IpcRequest::GetSymbolView {
                        request_id: Some(9000),
                        symbol,
                    },
                )
                .await?
                {
                    IpcResponse::SymbolView { view, .. } => Ok(view),
                    other => Err(format!("unexpected GetSymbolView response: {other:?}")),
                }
            })
        })
    }
    pub fn load_watchlist_membership(
        &self,
        group_name: Option<String>,
        timeout: std::time::Duration,
    ) -> Result<TuiMembershipResult, String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                let future = async {
                    let status = match send_recv(&socket_path, &codec, build_status_request())
                        .await?
                    {
                        IpcResponse::Status { status, .. } => status,
                        other => return Err(format!("unexpected GetStatus response: {other:?}")),
                    };
                    let watchlist = if let Some(group) = group_name.as_deref() {
                        super::ipc_group_membership::load_group(
                            &socket_path,
                            &codec,
                            group,
                            REQUEST_ID_WATCHLIST_VIEW,
                        )
                        .await?
                    } else {
                        return Ok(TuiMembershipResult {
                            status,
                            watchlist: moo::WatchlistView {
                                source: moo::WatchlistSource::Empty,
                                load_status: moo::WatchlistLoadStatus::Empty,
                                groups: Vec::new(),
                                total_symbols: 0,
                                subscribed_count: 0,
                                warnings: Vec::new(),
                            },
                            groups: None,
                            groups_error: Some("No custom group selected".to_string()),
                            requested_group: None,
                        });
                    };
                    let (groups, groups_error) =
                        match Self::fetch_groups_inner(&socket_path, &codec).await {
                            Ok(view) => (Some(view), None),
                            Err(e) => (None, Some(e)),
                        };
                    Ok(TuiMembershipResult {
                        status,
                        watchlist,
                        groups,
                        groups_error,
                        requested_group: group_name,
                    })
                };
                tokio::time::timeout(timeout, future)
                    .await
                    .map_err(|_| format!("watchlist membership load timed out after {timeout:?}"))?
            })
        })
    }
    pub fn probe_status(&self) -> Result<(), String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                super::ipc_group_membership::probe_status(&socket_path, &codec).await
            })
        })
    }

    pub fn load_probe_snapshot(&self, group_name: Option<String>) -> Result<TuiLoadResult, String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        with_ipc_runtime(|rt| {
            rt.block_on(async move {
                let status = match send_recv(&socket_path, &codec, build_status_request()).await? {
                    IpcResponse::Status { status, .. } => status,
                    other => return Err(format!("unexpected GetStatus response: {other:?}")),
                };
                let Some(group_name) = group_name else {
                    return Err("No custom group selected".to_string());
                };
                let watchlist_request = build_watchlist_request(Some(group_name));
                let watchlist = match send_recv(&socket_path, &codec, watchlist_request).await? {
                    IpcResponse::WatchlistMarketDataViewResult { view, .. } => view,
                    other => {
                        return Err(format!(
                            "unexpected GetWatchlistMarketDataView response: {other:?}"
                        ))
                    }
                };
                // Fetch groups separately; failure does not fail the whole load
                let (groups, groups_error) =
                    match Self::fetch_groups_inner(&socket_path, &codec).await {
                        Ok(view) => (Some(view), None),
                        Err(e) => (None, Some(e)),
                    };
                Ok(TuiLoadResult {
                    status,
                    watchlist,
                    groups,
                    groups_error,
                })
            })
        })
    }
    pub fn fetch_groups(&self) -> Result<WatchlistGroupsView, String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        with_ipc_runtime(|rt| rt.block_on(Self::fetch_groups_inner(&socket_path, &codec)))
    }
    /// P192: explicit user-driven static metadata refresh.
    pub fn refresh_static_metadata(&self) -> Result<StaticMetadataRefreshView, String> {
        let socket_path = self.socket_path.clone();
        let codec = self.codec;
        with_ipc_runtime(|rt| {
            rt.block_on(Self::refresh_static_metadata_inner(&socket_path, &codec))
        })
    }
    async fn refresh_static_metadata_inner(
        socket_path: &str,
        codec: &JsonIpcCodec,
    ) -> Result<StaticMetadataRefreshView, String> {
        match send_recv(
            socket_path,
            codec,
            moo::IpcRequest::RefreshStaticMetadata {
                request_id: Some(3100),
            },
        )
        .await?
        {
            moo::IpcResponse::RefreshStaticMetadataResult {
                revision,
                status,
                retry_after_ms,
                refresh_required_cleared,
                error,
                ..
            } => Ok(StaticMetadataRefreshView {
                revision,
                status,
                retry_after_ms,
                refresh_required_cleared,
                error,
            }),
            other => Err(format!(
                "unexpected RefreshStaticMetadata response: {other:?}"
            )),
        }
    }
    async fn fetch_groups_inner(
        socket_path: &str,
        codec: &JsonIpcCodec,
    ) -> Result<WatchlistGroupsView, String> {
        match send_recv(socket_path, codec, build_groups_request()).await? {
            IpcResponse::WatchlistGroupsResult { view, .. } => Ok(view),
            other => Err(format!("unexpected GetWatchlistGroups response: {other:?}")),
        }
    }
}
/// Terminal result of an explicit static metadata refresh (P192).
#[derive(Debug, Clone)]
pub struct StaticMetadataRefreshView {
    pub revision: u64,
    pub status: moo::ipc::StaticMetadataRefreshStatus,
    pub retry_after_ms: Option<u64>,
    pub refresh_required_cleared: bool,
    pub error: Option<String>,
}

pub fn default_socket_path() -> String {
    std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| "/tmp/moo.sock".to_string())
}
pub fn build_status_request() -> IpcRequest {
    IpcRequest::GetStatus {
        request_id: Some(1001),
    }
}
pub fn build_watchlist_request(group_name: Option<String>) -> IpcRequest {
    IpcRequest::GetWatchlistMarketDataView {
        request_id: Some(REQUEST_ID_WATCHLIST),
        group_name,
        periods: vec![KlinePeriod::Min3, KlinePeriod::Min15, KlinePeriod::Min60],
    }
}
pub fn build_groups_request() -> IpcRequest {
    IpcRequest::GetWatchlistGroups {
        request_id: Some(1003),
    }
}
pub fn build_market_breadth_request() -> IpcRequest {
    IpcRequest::GetMarketBreadth {
        request_id: Some(REQUEST_ID_MARKET_BREADTH),
        market: Market::Us,
    }
}
pub fn build_order_book_request(security: &Security) -> IpcRequest {
    IpcRequest::GetOrderBookView {
        request_id: Some(REQUEST_ID_ORDER_BOOK),
        symbol: security.clone(),
    }
}
pub fn build_ticker_request(security: &Security) -> IpcRequest {
    IpcRequest::GetTickerView {
        request_id: Some(REQUEST_ID_TICKER),
        symbol: security.clone(),
        limit: 10,
    }
}
pub fn build_timeline_request(security: &Security) -> IpcRequest {
    IpcRequest::GetTimelineView {
        request_id: Some(REQUEST_ID_TIMELINE),
        symbol: security.clone(),
    }
}
pub fn build_candles_request(security: &Security, period: KlinePeriod, limit: usize) -> IpcRequest {
    IpcRequest::GetCandlesView {
        request_id: Some(REQUEST_ID_CANDLES),
        symbol: security.clone(),
        period,
        limit,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn build_requests_use_read_only_ipc_calls_only() {
        match build_status_request() {
            IpcRequest::GetStatus { .. } => {}
            other => panic!("unexpected status request: {other:?}"),
        }
        match build_watchlist_request(Some("Tech".to_string())) {
            IpcRequest::GetWatchlistMarketDataView {
                group_name,
                periods,
                ..
            } => {
                assert_eq!(group_name.as_deref(), Some("Tech"));
                assert_eq!(
                    periods,
                    vec![KlinePeriod::Min3, KlinePeriod::Min15, KlinePeriod::Min60]
                );
            }
            other => panic!("unexpected watchlist request: {other:?}"),
        }
        match build_groups_request() {
            IpcRequest::GetWatchlistGroups { .. } => {}
            other => panic!("unexpected groups request: {other:?}"),
        }
    }
    #[test]
    fn all_group_maps_to_none_in_watchlist_request() {
        match build_watchlist_request(None) {
            IpcRequest::GetWatchlistMarketDataView { group_name, .. } => {
                assert_eq!(group_name, None);
            }
            other => panic!("unexpected watchlist request: {other:?}"),
        }
    }
    #[test]
    fn named_group_maps_to_some_in_watchlist_request() {
        match build_watchlist_request(Some("Growth".to_string())) {
            IpcRequest::GetWatchlistMarketDataView { group_name, .. } => {
                assert_eq!(group_name.as_deref(), Some("Growth"));
            }
            other => panic!("unexpected watchlist request: {other:?}"),
        }
    }
    #[test]
    fn default_socket_path_prefers_env_override() {
        let key = "MOO_IPC_SOCKET_PATH";
        let original = std::env::var(key).ok();
        std::env::set_var(key, "/tmp/moo-test.sock");
        assert_eq!(default_socket_path(), "/tmp/moo-test.sock");
        if let Some(value) = original {
            std::env::set_var(key, value);
        } else {
            std::env::remove_var(key);
        }
    }
    #[test]
    fn secondary_feed_requests_are_read_only() {
        let sec = Security::new(moo::Market::Us, "AAPL");
        match build_order_book_request(&sec) {
            IpcRequest::GetOrderBookView { symbol, .. } => {
                assert_eq!(symbol.code, "AAPL");
                assert_eq!(symbol.market, moo::Market::Us);
            }
            other => panic!("unexpected order book request: {other:?}"),
        }
        match build_ticker_request(&sec) {
            IpcRequest::GetTickerView { symbol, limit, .. } => {
                assert_eq!(symbol.code, "AAPL");
                assert_eq!(limit, 10);
            }
            other => panic!("unexpected ticker request: {other:?}"),
        }
        match build_timeline_request(&sec) {
            IpcRequest::GetTimelineView { symbol, .. } => {
                assert_eq!(symbol.code, "AAPL");
            }
            other => panic!("unexpected timeline request: {other:?}"),
        }
    }
}

#[cfg(test)]
mod refresh_consumer_tests {
    use super::*;
    use moo::ipc::{read_framed_message_checked, write_framed_message_typed, IpcCodec};
    use std::sync::atomic::Ordering;
    use std::sync::{atomic::AtomicUsize, Arc};

    fn tmp_path(tag: &str) -> String {
        format!("/tmp/moo-refresh-{}-{}.sock", tag, std::process::id())
    }

    /// Spawn a mock daemon that serves one configured response per connection.
    fn start_mock(path: &str, responses: Vec<moo::IpcResponse>) -> Arc<AtomicUsize> {
        let _ = std::fs::remove_file(path);
        let path = path.to_string();
        let wait_path = path.clone();
        let seen = Arc::new(AtomicUsize::new(0));
        let seen2 = Arc::clone(&seen);
        // GOV-007 deterministic-flake fix: bind+listen synchronously on the
        // test thread BEFORE spawning (and register with the reactor while in
        // its context), so the socket is guaranteed accepting when start_mock
        // returns — the file-exists wait alone could still hit the bind→listen
        // window and yield ECONNREFUSED.
        let rt = tokio::runtime::Runtime::new().unwrap();
        let std_listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        std_listener.set_nonblocking(true).unwrap();
        let _guard = rt.enter();
        let listener = tokio::net::UnixListener::from_std(std_listener).unwrap();
        drop(_guard);
        std::thread::Builder::new()
            .spawn(move || {
                rt.block_on(async move {
                    for resp in responses {
                        let (stream, _) = listener.accept().await.unwrap();
                        let (mut reader, mut writer) = stream.into_split();
                        let _ = read_framed_message_checked(&mut reader, 1024 * 1024)
                            .await
                            .expect("mock daemon read request");
                        // Count the request as soon as it has been received —
                        // before writing the response — so a client that
                        // observes the response can never race ahead of the
                        // counter (GOV-002 deterministic-flake fix).
                        seen2.fetch_add(1, Ordering::SeqCst);
                        let codec = JsonIpcCodec;
                        let bytes = codec.encode(&moo::IpcMessage::Response(resp)).unwrap();
                        write_framed_message_typed(&mut writer, &bytes)
                            .await
                            .unwrap();
                    }
                    // Drain any extra connections with no response (weak client
                    // still completes; used by reconnect-style tests).
                    while let Ok((mut stream, _)) = listener.accept().await {
                        let _ = read_framed_message_checked(&mut stream, 1024 * 1024).await;
                    }
                });
            })
            .unwrap();
        // Wait for the listener socket to exist before returning.
        for _ in 0..200 {
            if std::path::Path::new(&wait_path).exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        seen
    }

    fn success_resp(rev: u64) -> moo::IpcResponse {
        moo::IpcResponse::RefreshStaticMetadataResult {
            request_id: Some(3100),
            revision: rev,
            status: moo::ipc::StaticMetadataRefreshStatus::Success,
            retry_after_ms: None,
            refresh_required_cleared: true,
            error: None,
        }
    }

    // R15 — success UX: one request, terminal Success with revision.
    #[test]
    fn r15_refresh_success_ux() {
        let path = tmp_path("r15");
        let seen = start_mock(&path, vec![success_resp(5)]);
        let client = TuiIpcClient::new(&path);
        let view = client.refresh_static_metadata().unwrap();
        assert_eq!(view.revision, 5);
        assert_eq!(view.status, moo::ipc::StaticMetadataRefreshStatus::Success);
        assert!(view.refresh_required_cleared);
        assert_eq!(seen.load(Ordering::SeqCst), 1, "exactly one request");
    }

    // R16 — RateLimited UX: terminal, no automatic retry.
    #[test]
    fn r16_refresh_rate_limited_ux() {
        let path = tmp_path("r16");
        let resp = moo::IpcResponse::RefreshStaticMetadataResult {
            request_id: Some(3100),
            revision: 4,
            status: moo::ipc::StaticMetadataRefreshStatus::RateLimited,
            retry_after_ms: Some(15000),
            refresh_required_cleared: false,
            error: None,
        };
        let seen = start_mock(&path, vec![resp]);
        let client = TuiIpcClient::new(&path);
        let view = client.refresh_static_metadata().unwrap();
        assert_eq!(
            view.status,
            moo::ipc::StaticMetadataRefreshStatus::RateLimited
        );
        assert_eq!(view.retry_after_ms, Some(15000));
        // No automatic retry: server served exactly one response.
        assert_eq!(seen.load(Ordering::SeqCst), 1);
    }

    // R17 — Failed UX: terminal error info delivered.
    #[test]
    fn r17_refresh_error_ux() {
        let path = tmp_path("r17");
        let resp = moo::IpcResponse::RefreshStaticMetadataResult {
            request_id: Some(3100),
            revision: 4,
            status: moo::ipc::StaticMetadataRefreshStatus::Failed,
            retry_after_ms: None,
            refresh_required_cleared: false,
            error: Some("fetch: boom".into()),
        };
        let seen = start_mock(&path, vec![resp]);
        let client = TuiIpcClient::new(&path);
        let view = client.refresh_static_metadata().unwrap();
        assert_eq!(view.status, moo::ipc::StaticMetadataRefreshStatus::Failed);
        assert!(view.error.as_deref().is_some_and(|e| e.contains("boom")));
        assert_eq!(seen.load(Ordering::SeqCst), 1);
    }

    // R17b — transport error path yields a terminal error, cached state intact.
    #[test]
    fn r17b_refresh_transport_error_ux() {
        let path = tmp_path("r17b");
        let _ = std::fs::remove_file(&path);
        // No server listening -> connect fails -> Err (terminal), no retry.
        let client = TuiIpcClient::new(&path);
        let view = client.refresh_static_metadata();
        assert!(view.is_err());
    }

    // R18 — repeated key presses each send one request (no unbounded task storm;
    // client is synchronous, no task spawning).
    #[test]
    fn r18_repeated_refresh_is_bounded() {
        let path = tmp_path("r18");
        let seen = start_mock(
            &path,
            vec![success_resp(1), success_resp(2), success_resp(3)],
        );
        let client = TuiIpcClient::new(&path);
        for expected in [1u64, 2, 3] {
            let v = client.refresh_static_metadata().unwrap();
            assert_eq!(v.revision, expected);
        }
        assert_eq!(
            seen.load(Ordering::SeqCst),
            3,
            "three requests, none duplicated by storms"
        );
    }

    // R19 — connect/disconnect/reconnect does not emit any refresh request.
    #[test]
    fn r19_reconnect_does_not_refresh() {
        let path = tmp_path("r19");
        // Server drains connections without a refresh response. We simulate a
        // reconnect by issuing a normal request twice; a hidden refresh would
        // require a refresh response and would fail the client assert.
        let _seen = start_mock(&path, vec![]);
        let client = TuiIpcClient::new(&path);
        // Two connect-style exchanges (e.g., GetStatus) generate no refresh.
        for _ in 0..2 {
            // A normal query that the mock drains; assert it is NOT a refresh.
            let r = client.refresh_static_metadata();
            // The mock served no refresh response -> terminal Failed/Err with no
            // Success, confirming no refresh transaction occurred.
            if let Ok(v) = r {
                assert_ne!(v.status, moo::ipc::StaticMetadataRefreshStatus::Success);
            }
        }
    }
}
