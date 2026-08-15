use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use crate::tui::ipc::{TuiIpcClient, TuiMembershipResult};
use moo::{CandleView, MarketBreadthSnapshot, RsBenchmarkPolicy, Security, SymbolView};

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
    RsBatch(Result<moo::app::runtime::rs_hydration_batch::MultiSymbolRsBatch, String>),
    Complete,
}

#[derive(Debug)]
pub(crate) struct StartupWorker {
    generation: u64,
    rx: mpsc::Receiver<StartupEvent>,
}

impl StartupWorker {
    pub(crate) fn start_rs_only(
        generation: u64,
        client: TuiIpcClient,
        securities: Vec<Security>,
        request_timeout: Duration,
        benchmark_policy: RsBenchmarkPolicy,
        benchmark_policy_generation: u64,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let benchmark = benchmark_policy.default.as_str().to_string();
        let symbol_count = securities.len();
        thread::spawn(move || {
            tracing::info!(target: "rs_switch_trace", stage = "RS_ONLY_WORKER_START", benchmark = %benchmark, rs_hydration_generation = generation, policy_generation = benchmark_policy_generation, symbol_count, "RS-only worker started");
            let batch = compute_rs_batch(
                &client,
                &securities,
                generation,
                &benchmark_policy,
                benchmark_policy_generation,
            );
            if let Ok(batch) = &batch {
                tracing::info!(target: "rs_switch_trace", stage = "RS_BATCH_CREATED", benchmark = %batch.benchmark, rs_hydration_generation = batch.startup_generation, policy_generation = batch.benchmark_policy_generation, symbol_count = batch.results.len(), sample_count = batch.results.iter().map(|r| r.samples.len()).sum::<usize>(), "RS batch created");
            }
            tracing::info!(target: "rs_switch_trace", stage = "RS_BATCH_CHANNEL_SEND", benchmark = %benchmark, rs_hydration_generation = generation, policy_generation = benchmark_policy_generation, "RS batch sent to TUI channel");
            let _ = tx.send(StartupEvent::RsBatch(batch));
            let _ = tx.send(StartupEvent::Complete);
            let _ = request_timeout;
        });
        Self { generation, rx }
    }

    pub(crate) fn start(
        generation: u64,
        client: TuiIpcClient,
        group: Option<String>,
        request_timeout: Duration,
        benchmark_policy: RsBenchmarkPolicy,
        benchmark_policy_generation: u64,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let started = Instant::now();
            let membership_request =
                crate::tui::startup_trace::milestone_begin("MEMBERSHIP_REQUEST");
            let membership = client.load_watchlist_membership(group, request_timeout);
            membership_request.end();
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
            let core_symbols = membership.status.diagnostics.core_symbols.clone();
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
            let _ = tx.send(StartupEvent::RsBatch(compute_rs_batch(
                &client,
                &securities,
                generation,
                &benchmark_policy,
                benchmark_policy_generation,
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

/// BUGFIX-B08: compute the ENTIRE historical RS batch off the main thread.
/// Fetches one current-session K_1M series per watchlist symbol plus the
/// benchmark (US.QQQ), converts candles to bars, aligns minutes, computes
/// every per-minute RS sample (pure `calculate_rs1m`), and returns ONE
/// immutable `MultiSymbolRsBatch`.  No App mutation, store write, public
/// revision, event, or draw request happens on this thread.
fn compute_rs_batch(
    client: &TuiIpcClient,
    securities: &[Security],
    startup_generation: u64,
    benchmark_policy: &RsBenchmarkPolicy,
    benchmark_policy_generation: u64,
) -> Result<moo::app::runtime::rs_hydration_batch::MultiSymbolRsBatch, String> {
    use moo::app::runtime::rs_hydration_batch::compute_symbol_rs;
    use moo::app::runtime::session::SessionResolver;
    use moo_domain::UtcMillis;

    let rs_compute = crate::tui::startup_trace::milestone_begin("RS_BATCH_COMPUTE_BEGIN");
    crate::tui::startup_trace::milestone("TIMELINE_HISTORY_REQUEST_BEGIN");

    let benchmark = benchmark_policy.default.security();
    let mut all: Vec<Security> = securities.to_vec();
    all.push(benchmark.clone());
    all.sort_by(|a, b| {
        moo::api::helpers::format_symbol(a).cmp(&moo::api::helpers::format_symbol(b))
    });
    all.dedup();
    let mut candles_by_symbol = Vec::new();
    let mut first_history_result = false;
    for security in all {
        match client.get_candles_view(&security, moo::KlinePeriod::Min1, 390) {
            Ok(view) => {
                if !first_history_result {
                    first_history_result = true;
                    crate::tui::startup_trace::milestone("TIMELINE_HISTORY_FIRST_RESULT");
                }
                candles_by_symbol.push((security, view.items));
            }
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
    if candles_by_symbol.is_empty() {
        crate::tui::startup_trace::milestone("TIMELINE_HISTORY_COMPLETE");
        rs_compute.end();
        crate::tui::startup_trace::milestone("RS_BATCH_COMPUTE_END");
        return Ok(moo::app::runtime::rs_hydration_batch::MultiSymbolRsBatch {
            startup_generation,
            benchmark_policy_generation,
            benchmark: benchmark_policy.default.symbol().clone(),
            session_id: SessionResolver::for_timestamp(UtcMillis::from_unix_millis(
                chrono::Utc::now().timestamp_millis(),
            ))
            .session_id(),
            anchor_date: None,
            benchmark_bars: Vec::new(),
            results: Vec::new(),
        });
    }

    // 000P.4: the market data date is authoritative.  Use it as the
    // conversion session so `candle_to_one_minute_bar` accepts the candles;
    // the main thread re-anchors the live runtime to this session.
    let anchor_date = candles_by_symbol
        .iter()
        .filter_map(|(_, candles)| {
            candles.iter().find_map(|candle| {
                chrono::NaiveDate::parse_from_str(
                    &candle.time[..10.min(candle.time.len())],
                    "%Y-%m-%d",
                )
                .ok()
            })
        })
        .min();
    let clock_session = SessionResolver::for_timestamp(UtcMillis::from_unix_millis(
        chrono::Utc::now().timestamp_millis(),
    ))
    .session_id();
    let session_id = match anchor_date {
        Some(date) => {
            let d = date.format("%Y-%m-%d").to_string();
            let parts: Vec<&str> = d.split('-').collect();
            moo_domain::SessionId::new(moo_domain::MarketDate::new(
                parts[0].parse().expect("year"),
                parts[1].parse().expect("month"),
                parts[2].parse().expect("day"),
            ))
        }
        None => clock_session,
    };
    let current = moo::app::runtime::hydration::current_session_minute(session_id);

    let benchmark_symbol = benchmark_policy.default.symbol().clone();
    let benchmark_bars = candles_by_symbol
        .iter()
        .find(|(security, _)| *security == benchmark)
        .map(|(_, candles)| {
            let bars = moo::app::runtime::rs_hydration_batch::convert_candles(
                &benchmark, candles, session_id, current,
            );
            moo::app::runtime::rs_trace::trace(
                "hydrate_fetched",
                &[
                    ("security", moo::api::helpers::format_symbol(&benchmark)),
                    ("request_period", "Min1".to_string()),
                    ("candles_received", candles.len().to_string()),
                    ("candle_response_dates", candle_response_dates(candles)),
                    (
                        "candles_rejected",
                        candles.len().saturating_sub(bars.len()).to_string(),
                    ),
                    ("bars", bars.len().to_string()),
                ],
            );
            bars
        })
        .unwrap_or_default();

    let mut results = Vec::new();
    for (security, candles) in &candles_by_symbol {
        if *security == benchmark {
            continue;
        }
        let Ok(tracked_symbol) =
            moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(security))
        else {
            continue;
        };
        let benchmark_candles: &[CandleView] = candles_by_symbol
            .iter()
            .find(|(s, _)| *s == benchmark)
            .map(|(_, c)| c.as_slice())
            .unwrap_or(&[]);
        let series = compute_symbol_rs(
            session_id,
            current,
            security,
            &tracked_symbol,
            &benchmark,
            &benchmark_symbol,
            candles,
            benchmark_candles,
        );
        moo::app::runtime::rs_trace::trace(
            "hydrate_fetched",
            &[
                ("security", moo::api::helpers::format_symbol(security)),
                ("request_period", "Min1".to_string()),
                ("candles_received", candles.len().to_string()),
                ("candle_response_dates", candle_response_dates(candles)),
                (
                    "candles_rejected",
                    candles
                        .len()
                        .saturating_sub(series.tracked_bars.len())
                        .to_string(),
                ),
                ("bars", series.tracked_bars.len().to_string()),
            ],
        );
        moo::app::runtime::rs_trace::trace(
            "hydrate_reconstructed",
            &[
                ("tracked", tracked_symbol.as_str().to_string()),
                ("minutes", series.samples.len().to_string()),
            ],
        );
        results.push(series);
    }

    crate::tui::startup_trace::milestone("TIMELINE_HISTORY_COMPLETE");
    rs_compute.end();
    crate::tui::startup_trace::milestone("RS_BATCH_COMPUTE_END");
    Ok(moo::app::runtime::rs_hydration_batch::MultiSymbolRsBatch {
        startup_generation,
        benchmark_policy_generation,
        benchmark: benchmark_symbol,
        session_id,
        anchor_date,
        benchmark_bars,
        results,
    })
}

fn candle_response_dates(candles: &[CandleView]) -> String {
    let date = |candle: &CandleView| candle.time.chars().take(10).collect::<String>();
    match (candles.first(), candles.last()) {
        (Some(first), Some(last)) => format!("{}..{}", date(first), date(last)),
        _ => "none".into(),
    }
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
