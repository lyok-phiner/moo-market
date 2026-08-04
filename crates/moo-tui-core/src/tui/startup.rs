use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use crate::tui::ipc::{TuiIpcClient, TuiMembershipResult};
use moo::{app::runtime::rs_trace, CandleView, MarketBreadthSnapshot, Security, SymbolView};

/// Canonical startup worker (BUGFIX-B05 clean break).
///
/// Exactly one background flow owns every non-critical startup fetch:
///
/// 1. `Membership` — the only hard prerequisite (watchlist ready).
/// 2. `Breadth` / `EtfMembership` — deferable, run in parallel after
///    membership.
/// 3. `CoreQuotes` / `RsCandles` — background hydration; never blocks the
///    first watchlist render, the selected quote, or the selected chart.
/// 4. `Complete`.
///
/// The main loop applies each event when it arrives; no milestone waits on
/// a later event.
#[derive(Debug)]
pub(crate) enum StartupEvent {
    Membership(Box<Result<TuiMembershipResult, String>>),
    Breadth(Result<MarketBreadthSnapshot, String>),
    EtfMembership(Result<Vec<Security>, String>),
    EtfCachedQuotes(Result<Vec<(Security, SymbolView)>, String>),
    CoreQuotes(Result<Vec<(Security, SymbolView)>, String>),
    RsCandles(Result<Vec<(Security, Vec<CandleView>)>, String>),
    Complete,
}

#[derive(Debug)]
pub(crate) struct StartupWorker {
    generation: u64,
    rx: mpsc::Receiver<StartupEvent>,
}

impl StartupWorker {
    pub(crate) fn start(
        generation: u64,
        client: TuiIpcClient,
        group: Option<String>,
        request_timeout: Duration,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let started = Instant::now();
            let membership = client.load_watchlist_membership(group, request_timeout);
            let failed = membership.is_err();
            if failed {
                let _ = tx.send(StartupEvent::Membership(Box::new(membership)));
                let _ = tx.send(StartupEvent::Complete);
                record_timing("startup_attempt_failed", started, "background_ipc_wait");
                return;
            }
            // Membership succeeded: extract the symbol sets for background
            // hydration, then run every deferable fetch in parallel.
            let membership = membership.expect("membership checked above");
            let _ = tx.send(StartupEvent::Membership(Box::new(Ok(membership.clone()))));
            let requested_group = membership.requested_group.clone();
            let securities: Vec<Security> =
                membership_symbols(&membership.watchlist, requested_group.as_deref())
                    .into_iter()
                    .map(|symbol| symbol.symbol.clone())
                    .collect();
            let core_symbols = membership
                .status
                .diagnostics
                .core_symbols
                .clone();
            let _ = tx.send(StartupEvent::Breadth(
                client.load_market_breadth(request_timeout),
            ));
            let etf = client
                .load_watchlist_membership(Some("ETF".to_string()), request_timeout)
                .map(|result| {
                    result
                        .watchlist
                        .groups
                        .into_iter()
                        .flat_map(|group| group.symbols.into_iter().map(|view| view.symbol))
                        .collect()
                });
            let _ = tx.send(StartupEvent::EtfMembership(etf.clone()));
            // Background hydration (BUGFIX-B05): fetch ETF cached quotes off
            // the main thread (previously hydrate_etf_cached_quotes blocked
            // the first chart for every ETF member's synchronous IPC).
            let etf_quotes = match &etf {
                Ok(members) => fetch_cached_quotes(&client, members),
                Err(_) => Ok(Vec::new()),
            };
            let _ = tx.send(StartupEvent::EtfCachedQuotes(etf_quotes));
            // Background hydration: core-symbol quotes and RS1M historical
            // candles.  These are the slow synchronous-IPC fetches that used
            // to block the main thread in apply_membership_result.
            let _ = tx.send(StartupEvent::CoreQuotes(fetch_core_quotes(
                &client,
                &core_symbols,
            )));
            let _ = tx.send(StartupEvent::RsCandles(fetch_rs_candles(
                &client,
                &securities,
            )));
            let _ = tx.send(StartupEvent::Complete);
            moo::performance::record(
                moo::performance::Metric::StartupDataReady,
                started.elapsed(),
            );
            record_timing("startup_data_ready", started, "background_ipc_wait");
            tracing::info!(
                generation,
                elapsed_ms = started.elapsed().as_millis(),
                wait_kind = "background_ipc_wait",
                "TUI startup data load completed"
            );
        });
        Self { generation, rx }
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn try_recv(&self) -> Result<StartupEvent, mpsc::TryRecvError> {
        self.rx.try_recv()
    }
}

/// Fetch cached daemon BasicQuote views for the core symbols (one-shot).
fn fetch_core_quotes(
    client: &TuiIpcClient,
    core_symbols: &[Security],
) -> Result<Vec<(Security, SymbolView)>, String> {
    fetch_cached_quotes(client, core_symbols)
}

/// Fetch cached daemon symbol views for an arbitrary symbol list (used for
/// core symbols and ETF members in the background startup worker).
fn fetch_cached_quotes(
    client: &TuiIpcClient,
    symbols: &[Security],
) -> Result<Vec<(Security, SymbolView)>, String> {
    let mut views = Vec::new();
    for security in symbols {
        match client.load_cached_symbol_view(security.clone()) {
            Ok(view) => views.push((security.clone(), view)),
            Err(err) => {
                tracing::warn!(?err, "failed to fetch cached symbol view");
            }
        }
    }
    Ok(views)
}

/// Fetch one current-session K_1M candle series per watchlist symbol plus the
/// RS benchmark (US.QQQ) for historical reconstruction.
fn fetch_rs_candles(
    client: &TuiIpcClient,
    securities: &[Security],
) -> Result<Vec<(Security, Vec<CandleView>)>, String> {
    let benchmark = Security::new(moo::Market::Us, "QQQ");
    let mut all: Vec<Security> = securities.to_vec();
    all.push(benchmark);
    all.sort_by(|a, b| {
        moo::api::helpers::format_symbol(a).cmp(&moo::api::helpers::format_symbol(b))
    });
    all.dedup();
    let mut candles_by_symbol = Vec::new();
    for security in all {
        match client.get_candles_view(&security, moo::KlinePeriod::Min1, 390) {
            Ok(view) => candles_by_symbol.push((security, view.items)),
            Err(err) => {
                moo::app::runtime::rs_trace::trace(
                    "hydrate_fetch_failed",
                    &[("security", moo::api::helpers::format_symbol(&security))],
                );
                tracing::warn!(
                    symbol = %moo::api::helpers::format_symbol(&security),
                    ?err,
                    "RS1m hydration fetch failed"
                );
            }
        }
    }
    Ok(candles_by_symbol)
}

fn membership_symbols<'a>(
    watchlist: &'a moo::WatchlistView,
    requested_group: Option<&str>,
) -> Vec<&'a moo::WatchlistSymbolView> {
    let mut symbols = Vec::new();
    for group in &watchlist.groups {
        if group_matches(group, requested_group) {
            symbols.extend(group.symbols.iter());
        }
    }
    symbols.sort_by_key(|symbol| moo::api::helpers::format_symbol(&symbol.symbol));
    symbols.dedup_by(|a, b| a.symbol == b.symbol);
    symbols
}

fn group_matches(group: &moo::WatchlistGroupView, requested_group: Option<&str>) -> bool {
    requested_group.is_none_or(|requested| group.name == requested)
}

pub fn retry_delay(attempt: u32) -> Duration {
    const INITIAL: Duration = Duration::from_millis(250);
    const MAXIMUM: Duration = Duration::from_secs(8);
    let shift = attempt.saturating_sub(1).min(5);
    INITIAL.saturating_mul(1_u32 << shift).min(MAXIMUM)
}

pub(crate) fn record_timing(stage: &str, started: Instant, wait_kind: &str) {
    if std::env::var_os("MOO_STARTUP_TIMING").is_some() {
        eprintln!(
            "MOO_STARTUP stage={stage} elapsed_ms={} wait_kind={wait_kind}",
            started.elapsed().as_millis()
        );
    }
}
