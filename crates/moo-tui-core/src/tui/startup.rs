use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use crate::tui::ipc::{TuiIpcClient, TuiMembershipResult};
use moo::{CandleView, MarketBreadthSnapshot, RsBenchmarkPolicy, Security, SymbolView};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PrivateFetchCounts {
    pub normal_bootstrap: u64,
    pub legacy_parity: u64,
    pub interactive_rebind: u64,
    pub other: u64,
}
static PRIVATE_NORMAL_BOOTSTRAP: AtomicU64 = AtomicU64::new(0);
static PRIVATE_LEGACY_PARITY: AtomicU64 = AtomicU64::new(0);
static PRIVATE_INTERACTIVE_REBIND: AtomicU64 = AtomicU64::new(0);
static PRIVATE_OTHER: AtomicU64 = AtomicU64::new(0);
static CANONICAL_ACQUISITIONS: std::sync::OnceLock<
    std::sync::Mutex<std::collections::BTreeMap<String, u64>>,
> = std::sync::OnceLock::new();

#[allow(dead_code)]
pub(crate) fn reset_p070_counters() {
    PRIVATE_NORMAL_BOOTSTRAP.store(0, Ordering::Relaxed);
    PRIVATE_LEGACY_PARITY.store(0, Ordering::Relaxed);
    PRIVATE_INTERACTIVE_REBIND.store(0, Ordering::Relaxed);
    PRIVATE_OTHER.store(0, Ordering::Relaxed);
    if let Some(counts) = CANONICAL_ACQUISITIONS.get() {
        counts.lock().expect("counter lock").clear();
    }
}
#[allow(dead_code)]
pub(crate) fn p070_private_fetch_counts() -> PrivateFetchCounts {
    PrivateFetchCounts {
        normal_bootstrap: PRIVATE_NORMAL_BOOTSTRAP.load(Ordering::Relaxed),
        legacy_parity: PRIVATE_LEGACY_PARITY.load(Ordering::Relaxed),
        interactive_rebind: PRIVATE_INTERACTIVE_REBIND.load(Ordering::Relaxed),
        other: PRIVATE_OTHER.load(Ordering::Relaxed),
    }
}
#[allow(dead_code)]
pub(crate) fn p070_canonical_acquisition_counts() -> std::collections::BTreeMap<String, u64> {
    CANONICAL_ACQUISITIONS
        .get_or_init(Default::default)
        .lock()
        .expect("counter lock")
        .clone()
}
fn record_private_fetch(category: &str) {
    match category {
        "NormalBootstrap" => {
            PRIVATE_NORMAL_BOOTSTRAP.fetch_add(1, Ordering::Relaxed);
        }
        "LegacyParity" => {
            PRIVATE_LEGACY_PARITY.fetch_add(1, Ordering::Relaxed);
        }
        "InteractiveRebind" => {
            PRIVATE_INTERACTIVE_REBIND.fetch_add(1, Ordering::Relaxed);
        }
        _ => {
            PRIVATE_OTHER.fetch_add(1, Ordering::Relaxed);
        }
    }
}
fn record_canonical_acquisition(security: &Security) {
    let key = moo::api::helpers::format_symbol(security);
    let mut counts = CANONICAL_ACQUISITIONS
        .get_or_init(Default::default)
        .lock()
        .expect("counter lock");
    *counts.entry(key).or_default() += 1;
}
pub(crate) fn p072_acceptance_trace_enabled() -> bool {
    std::env::var_os("MOO_ACCEPTANCE_TRACE").is_some()
}

fn p072_private_fetch_record(counts: PrivateFetchCounts) -> String {
    format!("P072_PRIVATE_FETCH_COUNTS normal_bootstrap={} legacy_parity={} interactive_rebind={} other={}", counts.normal_bootstrap, counts.legacy_parity, counts.interactive_rebind, counts.other)
}

fn p072_acquisition_record(counts: &std::collections::BTreeMap<String, u64>) -> String {
    let snapshot = counts
        .iter()
        .map(|(symbol, count)| format!("{symbol}={count}"))
        .collect::<Vec<_>>()
        .join(" ");
    format!("P072_CANONICAL_ACQUISITION_COUNTS {snapshot}")
}

pub(crate) fn p072_emit_private_fetch_counts() {
    if !p072_acceptance_trace_enabled() {
        return;
    }
    tracing::info!(target: "p072_acceptance", "{}", p072_private_fetch_record(p070_private_fetch_counts()));
}

pub(crate) fn p072_emit_canonical_acquisition_counts() {
    if !p072_acceptance_trace_enabled() {
        return;
    }
    tracing::info!(target: "p072_acceptance", "{}", p072_acquisition_record(&p070_canonical_acquisition_counts()));
}

fn canonical_pair_trust(
    tracked_available: bool,
    benchmark_available: bool,
) -> moo_domain::CanonicalProvenanceTrust {
    if tracked_available && benchmark_available {
        moo_domain::CanonicalProvenanceTrust::Canonical
    } else {
        moo_domain::CanonicalProvenanceTrust::LegacyPrivate
    }
}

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
    RsRebind(Box<Result<moo::app::runtime::rs_hydration_batch::SymbolRsRebindCandidate, String>>),
    Complete,
}

#[derive(Debug)]
pub(crate) struct StartupWorker {
    generation: u64,
    rx: mpsc::Receiver<StartupEvent>,
}

impl StartupWorker {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn start_symbol_rs_only(
        generation: u64,
        client: TuiIpcClient,
        symbol: Security,
        request_timeout: Duration,
        benchmark_policy: RsBenchmarkPolicy,
        benchmark_policy_generation: u64,
        old_benchmark: moo_domain::BenchmarkId,
        expected_store_revision: u64,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let result = compute_symbol_rs_rebind(
                &client,
                &symbol,
                generation,
                benchmark_policy_generation,
                &benchmark_policy,
                old_benchmark,
                expected_store_revision,
            );
            let _ = tx.send(StartupEvent::RsRebind(Box::new(result)));
            let _ = tx.send(StartupEvent::Complete);
            let _ = request_timeout;
        });
        Self { generation, rx }
    }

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
            tracing::info!(
                target = "lifecycle",
                stage = "STARTUP_WORKER_THREAD_START",
                generation,
                "STARTUP_WORKER"
            );
            let membership_request =
                crate::tui::startup_trace::milestone_begin("MEMBERSHIP_REQUEST");
            tracing::info!(
                target = "lifecycle",
                stage = "WORKER_GROUP_REQUEST_BEGIN",
                generation,
                "STARTUP_WORKER"
            );
            let membership = client.load_watchlist_membership(group, request_timeout);
            tracing::info!(
                target = "lifecycle",
                stage = "WORKER_GROUP_RESPONSE_END",
                generation,
                success = membership.is_ok(),
                elapsed_ms = started.elapsed().as_millis(),
                "STARTUP_WORKER"
            );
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
            tracing::info!(
                target = "lifecycle",
                stage = "STARTUP_WORKER_END",
                generation,
                status = "success",
                elapsed_ms = started.elapsed().as_millis(),
                "STARTUP_WORKER"
            );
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

/// Compute exactly one candidate for a selected-symbol benchmark rebind.
/// This function has no active runtime, policy, store, or cache mutation.
fn compute_symbol_rs_rebind(
    client: &TuiIpcClient,
    security: &Security,
    _generation: u64,
    policy_generation: u64,
    policy: &RsBenchmarkPolicy,
    old_benchmark: moo_domain::BenchmarkId,
    expected_store_revision: u64,
) -> Result<moo::app::runtime::rs_hydration_batch::SymbolRsRebindCandidate, String> {
    use moo::app::runtime::rs_hydration_batch::{compute_symbol_rs, SymbolRsRebindCandidate};
    use moo::app::runtime::session::SessionResolver;
    use moo_domain::UtcMillis;
    let symbol = moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(security))
        .map_err(|e| e.to_string())?;
    let target = policy.resolve_benchmark_for(&symbol);
    let target_security = target.security();
    record_private_fetch("InteractiveRebind");
    let tracked = client
        .get_candles_view(security, moo::KlinePeriod::Min1, 390)
        .map_err(|e| e.to_string())?;
    record_private_fetch("InteractiveRebind");
    let benchmark = client
        .get_candles_view(&target_security, moo::KlinePeriod::Min1, 390)
        .map_err(|e| e.to_string())?;
    // Use the market-data candle date as the candidate session identity. The
    // real Kitty failure showed that using the wall clock session here can
    // produce valid samples but no prepared cumulative state when the daemon
    // serves the latest completed session. This is the same authoritative
    // date rule used by the multi-symbol hydration batch.
    let session = session_id_from_candles(&tracked.items, &benchmark.items).unwrap_or_else(|| {
        SessionResolver::for_timestamp(UtcMillis::from_unix_millis(
            chrono::Utc::now().timestamp_millis(),
        ))
        .session_id()
    });
    let series = compute_symbol_rs(
        session,
        moo::app::runtime::hydration::current_session_minute(session),
        security,
        &symbol,
        &target_security,
        target.symbol(),
        &tracked.items,
        &benchmark.items,
    );
    Ok(SymbolRsRebindCandidate::from_series(
        series,
        old_benchmark,
        target,
        session,
        expected_store_revision,
        policy_generation,
        policy.clone(),
    ))
}

/// BUGFIX-B08: compute the ENTIRE historical RS batch off the main thread.
/// Fetches one current-session K_1M series per watchlist symbol plus the
/// benchmark (US.QQQ), converts candles to bars, aligns minutes, computes
/// every per-minute RS sample (pure `calculate_rs1m`), and returns ONE
/// immutable `MultiSymbolRsBatch`.  No App mutation, store write, public
/// revision, event, or draw request happens on this thread.
#[allow(dead_code)]
fn compute_rs_batch_legacy(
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

    let resolved: Vec<(Security, Security)> = securities
        .iter()
        .map(|security| {
            let symbol =
                moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(security))
                    .expect("canonical tracked symbol");
            (
                security.clone(),
                benchmark_policy.resolve_benchmark_for(&symbol).security(),
            )
        })
        .collect();
    let mut all: Vec<Security> = securities.to_vec();
    all.extend(resolved.iter().map(|(_, benchmark)| benchmark.clone()));
    all.sort_by(|a, b| {
        moo::api::helpers::format_symbol(a).cmp(&moo::api::helpers::format_symbol(b))
    });
    all.dedup();
    let mut candles_by_symbol = Vec::new();
    let mut first_history_result = false;
    for security in all {
        let private_candles = {
            record_private_fetch("LegacyParity");
            client.get_candles_view(&security, moo::KlinePeriod::Min1, 390)
        };
        match private_candles {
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
    let benchmark_bars = Vec::new();

    let mut results = Vec::new();
    for (security, candles) in &candles_by_symbol {
        if !securities.contains(security) {
            continue;
        }
        let tracked_symbol =
            moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(security))
                .expect("canonical tracked symbol");
        let benchmark_security = benchmark_policy
            .resolve_benchmark_for(&tracked_symbol)
            .security();
        let benchmark_symbol = benchmark_policy
            .resolve_benchmark_for(&tracked_symbol)
            .symbol()
            .clone();
        let benchmark_candles: &[CandleView] = candles_by_symbol
            .iter()
            .find(|(s, _)| *s == benchmark_security)
            .map(|(_, c)| c.as_slice())
            .unwrap_or(&[]);
        let series = compute_symbol_rs(
            session_id,
            current,
            security,
            &tracked_symbol,
            &benchmark_security,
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

fn compute_rs_batch(
    client: &TuiIpcClient,
    securities: &[Security],
    startup_generation: u64,
    benchmark_policy: &RsBenchmarkPolicy,
    benchmark_policy_generation: u64,
) -> Result<moo::app::runtime::rs_hydration_batch::MultiSymbolRsBatch, String> {
    use moo::app::runtime::rs_hydration_batch::{
        canonical_bar_to_one_minute_bar, compute_symbol_rs_from_canonical,
    };
    let mut resolved = Vec::new();
    let mut dependencies = securities.to_vec();
    for security in securities {
        let symbol =
            moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(security))
                .map_err(|e| e.to_string())?;
        let benchmark = benchmark_policy.resolve_benchmark_for(&symbol).security();
        resolved.push((security.clone(), benchmark.clone()));
        if !dependencies.contains(&benchmark) {
            dependencies.push(benchmark);
        }
    }
    let pinned = acquire_canonical_dependencies_with_retry(
        dependencies,
        |security| client.ensure_canonical_completed_series(security),
        |security| {
            client
                .get_canonical_completed_series(security)
                .map(|s| s.meta.revision.completed_revision)
        },
    )?;
    let session = pinned
        .values()
        .next()
        .map(|s| s.meta.key.market_session.clone())
        .ok_or_else(|| "CanonicalSessionMissing".to_string())?;
    let mut results = Vec::new();
    for (tracked, benchmark) in resolved {
        let tracked_series = pinned
            .get(&tracked)
            .ok_or_else(|| "CanonicalTrackedSeriesMissing".to_string())?;
        let benchmark_series = pinned
            .get(&benchmark)
            .ok_or_else(|| "CanonicalBenchmarkSeriesMissing".to_string())?;
        if tracked_series.meta.key.market_session != session
            || benchmark_series.meta.key.market_session != session
        {
            return Err("CanonicalSessionMismatch".into());
        }
        let tracked_bars: Vec<_> = tracked_series
            .bars
            .iter()
            .map(canonical_bar_to_one_minute_bar)
            .collect::<Result<_, _>>()?;
        let benchmark_bars: Vec<_> = benchmark_series
            .bars
            .iter()
            .map(canonical_bar_to_one_minute_bar)
            .collect::<Result<_, _>>()?;
        let tracked_symbol =
            moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(&tracked))
                .map_err(|e| e.to_string())?;
        let benchmark_symbol =
            moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(&benchmark))
                .map_err(|e| e.to_string())?;
        let sid = session_id_from_canonical(&session)?;
        let mut result = compute_symbol_rs_from_canonical(
            sid,
            &tracked_symbol,
            &benchmark_symbol,
            &tracked_bars,
            &benchmark_bars,
            tracked_series.meta.key.clone(),
            benchmark_series.meta.key.clone(),
            tracked_series.meta.revision.completed_revision,
            benchmark_series.meta.revision.completed_revision,
        );
        result.canonical_provenance.trust = canonical_pair_trust(
            !tracked_series.bars.is_empty(),
            !benchmark_series.bars.is_empty(),
        );
        if result.canonical_provenance.trust != moo_domain::CanonicalProvenanceTrust::Canonical {
            return Err("CanonicalPairUnavailableNoMixedTrust".into());
        }
        results.push(result);
    }
    Ok(moo::app::runtime::rs_hydration_batch::MultiSymbolRsBatch {
        startup_generation,
        benchmark_policy_generation,
        benchmark: benchmark_policy.default.symbol().clone(),
        session_id: session_id_from_canonical(&session)?,
        anchor_date: None,
        benchmark_bars: Vec::new(),
        results,
    })
}

const CANONICAL_RETRY_LIMIT: usize = 3;

/// Acquire a coherent dependency set.  The second closure is deliberately a
/// revision-only read: it is the deterministic test seam and prevents a
/// reread from being counted as a second dependency acquisition.
fn acquire_canonical_dependencies_with_retry<F, R>(
    dependencies: Vec<Security>,
    mut acquire: F,
    mut reread_revision: R,
) -> Result<std::collections::HashMap<Security, moo::CanonicalCompletedSeries>, String>
where
    F: FnMut(&Security) -> Result<moo::CanonicalCompletedSeries, String>,
    R: FnMut(&Security) -> Result<u64, String>,
{
    for _attempt in 0..CANONICAL_RETRY_LIMIT {
        let mut pinned = std::collections::HashMap::new();
        for dependency in &dependencies {
            record_canonical_acquisition(dependency);
            let series = acquire(dependency)?;
            if series.bars.is_empty() {
                return Err(format!("CanonicalSeriesBarsUnavailable:{dependency:?}"));
            }
            pinned.insert(dependency.clone(), series);
        }
        let stable = dependencies.iter().all(|dependency| {
            pinned.get(dependency).is_some_and(|series| {
                reread_revision(dependency)
                    .is_ok_and(|revision| revision == series.meta.revision.completed_revision)
            })
        });
        if stable {
            return Ok(pinned);
        }
    }
    Err("CanonicalDependencyRevisionExhausted".into())
}

#[allow(dead_code)]
#[allow(clippy::too_many_arguments)]
fn canonical_parity_mismatch(
    tracked: &str,
    benchmark: &str,
    session: &str,
    field: &str,
    minute: &str,
    legacy: impl std::fmt::Display,
    canonical: impl std::fmt::Display,
    tracked_revision: u64,
    benchmark_revision: u64,
) -> String {
    format!("CANONICAL_RS_PARITY_MISMATCH tracked={tracked} benchmark={benchmark} session={session} field={field} minute={minute} legacy={legacy} canonical={canonical} tracked_revision={tracked_revision} benchmark_revision={benchmark_revision}")
}

fn session_id_from_canonical(session: &str) -> Result<moo_domain::SessionId, String> {
    let p: Vec<_> = session.split('-').collect();
    if p.len() != 3 {
        return Err("CanonicalSessionInvalid".into());
    }
    Ok(moo_domain::SessionId::new(moo_domain::MarketDate::new(
        p[0].parse().map_err(|_| "CanonicalSessionInvalid")?,
        p[1].parse().map_err(|_| "CanonicalSessionInvalid")?,
        p[2].parse().map_err(|_| "CanonicalSessionInvalid")?,
    )))
}

fn session_id_from_candles(
    tracked: &[CandleView],
    benchmark: &[CandleView],
) -> Option<moo_domain::SessionId> {
    let date = tracked
        .iter()
        .chain(benchmark.iter())
        .filter_map(|candle| {
            chrono::NaiveDate::parse_from_str(&candle.time[..10.min(candle.time.len())], "%Y-%m-%d")
                .ok()
        })
        .min()?;
    Some(moo_domain::SessionId::new(moo_domain::MarketDate::new(
        date.format("%Y").to_string().parse().ok()?,
        date.format("%m").to_string().parse().ok()?,
        date.format("%d").to_string().parse().ok()?,
    )))
}

#[allow(dead_code)]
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

#[cfg(test)]
mod p069_acceptance_tests {
    use super::*;
    use moo::{
        CanonicalMinuteSeriesMeta, CanonicalOhlcvBar, CanonicalSessionState, Market, OneMinuteBar,
        TimelineDatasetKey, TimelineInterval, TimelineSessionScope,
    };
    use moo_domain::{MarketDate, MinuteIndex, SessionId, Symbol, UtcMillis};

    struct Fixture {
        session: SessionId,
        tracked: Security,
        benchmark: Security,
        candles_tracked: Vec<CandleView>,
        candles_benchmark: Vec<CandleView>,
        canonical_tracked: moo::CanonicalCompletedSeries,
        canonical_benchmark: moo::CanonicalCompletedSeries,
    }

    fn fixture(tracked_code: &str, benchmark_code: &str, state: CanonicalSessionState) -> Fixture {
        let session = SessionId::new(MarketDate::new(2024, 1, 2));
        let tracked = Security::new(Market::Us, tracked_code);
        let benchmark = Security::new(Market::Us, benchmark_code);
        let make = |security: &Security, base: f64| {
            (0..6u16)
                .map(|i| {
                    let open = base + i as f64 * 0.7;
                    let close = open + 0.25;
                    let high = close + 0.4;
                    let low = open - 0.3;
                    let ts = session.timestamp_for_index(MinuteIndex::try_new(i).unwrap());
                    let bar = OneMinuteBar::try_new(
                        Symbol::parse_qualified(format!("US.{}", security.code)).unwrap(),
                        ts,
                        "2024-01-02",
                        open,
                        high,
                        low,
                        close,
                        100 + i as i64,
                    )
                    .unwrap();
                    let candle = CandleView {
                        is_blank: false,
                        time: format!(
                            "2024-01-02 {:02}:{:02}:00",
                            9 + (30 + i) / 60,
                            (30 + i) % 60
                        ),
                        open: open.to_string(),
                        high: high.to_string(),
                        low: low.to_string(),
                        close: close.to_string(),
                        volume: bar.volume as i64,
                        turnover: None,
                    };
                    (bar, candle)
                })
                .unzip::<_, _, Vec<_>, Vec<_>>()
        };
        let (tracked_bars, candles_tracked) = make(&tracked, 100.0);
        let (benchmark_bars, candles_benchmark) = make(&benchmark, 200.0);
        let canonical =
            |security: Security, bars: Vec<OneMinuteBar>| moo::CanonicalCompletedSeries {
                meta: CanonicalMinuteSeriesMeta::for_timeline(
                    &TimelineDatasetKey {
                        symbol: security.clone(),
                        requested_trading_date: "2024-01-02".into(),
                        interval: TimelineInterval::OneMinute,
                        session_scope: TimelineSessionScope::Regular,
                    },
                    state,
                    7,
                    Some("2024-01-02T09:35:00".into()),
                    "P069-fixture",
                    1,
                ),
                bars: bars
                    .into_iter()
                    .map(|bar| CanonicalOhlcvBar {
                        symbol: security.clone(),
                        minute_ts: bar.minute_ts,
                        session_id: bar.session_id,
                        open: bar.open,
                        high: bar.high,
                        low: bar.low,
                        close: bar.close,
                        volume: bar.volume,
                    })
                    .collect(),
            };
        Fixture {
            session,
            tracked: tracked.clone(),
            benchmark: benchmark.clone(),
            candles_tracked,
            candles_benchmark,
            canonical_tracked: canonical(tracked, tracked_bars),
            canonical_benchmark: canonical(benchmark, benchmark_bars),
        }
    }

    fn assert_parity(f: &Fixture) {
        let tracked = Symbol::parse_qualified(format!("US.{}", f.tracked.code)).unwrap();
        let benchmark = Symbol::parse_qualified(format!("US.{}", f.benchmark.code)).unwrap();
        let legacy = moo::app::runtime::rs_hydration_batch::compute_symbol_rs(
            f.session,
            None,
            &f.tracked,
            &tracked,
            &f.benchmark,
            &benchmark,
            &f.candles_tracked,
            &f.candles_benchmark,
        );
        let cb = |s: &moo::CanonicalOhlcvBar| {
            moo::app::runtime::rs_hydration_batch::canonical_bar_to_one_minute_bar(s).unwrap()
        };
        let tb: Vec<_> = f.canonical_tracked.bars.iter().map(cb).collect();
        let bb: Vec<_> = f.canonical_benchmark.bars.iter().map(cb).collect();
        let canonical = moo::app::runtime::rs_hydration_batch::compute_symbol_rs_from_canonical(
            f.session,
            &tracked,
            &benchmark,
            &tb,
            &bb,
            f.canonical_tracked.meta.key.clone(),
            f.canonical_benchmark.meta.key.clone(),
            7,
            7,
        );
        assert_eq!(legacy.tracked_bars, tb);
        assert_eq!(legacy.benchmark_bars, bb);
        assert_eq!(
            legacy.samples.iter().map(|(m, _)| *m).collect::<Vec<_>>(),
            canonical
                .samples
                .iter()
                .map(|(m, _)| *m)
                .collect::<Vec<_>>()
        );
        for ((lm, ls), (cm, cs)) in legacy.samples.iter().zip(&canonical.samples) {
            assert_eq!(lm, cm);
            assert!(
                (ls.value.unwrap().as_decimal() - cs.value.unwrap().as_decimal()).abs() < 1e-12,
                "{}",
                canonical_parity_mismatch(
                    tracked.as_str(),
                    benchmark.as_str(),
                    "2024-01-02",
                    "value",
                    &format!("{}", lm.value()),
                    ls.value.unwrap().as_decimal(),
                    cs.value.unwrap().as_decimal(),
                    7,
                    7
                )
            );
        }
        assert_eq!(
            canonical.canonical_provenance.trust,
            moo::CanonicalProvenanceTrust::Canonical
        );
    }

    #[test]
    fn p069_canonical_vs_legacy_parity_fixture_matrix() {
        for (tracked, benchmark) in [
            ("GTLB", "IGV"),
            ("GTLB", "SPY"),
            ("NOW", "IGV"),
            ("PATH", "IGV"),
            ("ORCL", "IGV"),
        ] {
            assert_parity(&fixture(
                tracked,
                benchmark,
                CanonicalSessionState::SessionClosed,
            ));
        }
    }

    #[test]
    fn p069_revision_reread_stable_retry_and_exhaustion() {
        let f = fixture("GTLB", "IGV", CanonicalSessionState::SessionClosed);
        let deps = vec![f.tracked.clone(), f.benchmark.clone()];
        let mut reads = 0;
        let stable = acquire_canonical_dependencies_with_retry(
            deps.clone(),
            |s| {
                Ok(if s == &f.tracked {
                    f.canonical_tracked.clone()
                } else {
                    f.canonical_benchmark.clone()
                })
            },
            |_s| {
                reads += 1;
                Ok(7)
            },
        );
        assert!(stable.is_ok());
        assert_eq!(reads, 2);
        let mut rereads = 0;
        let retried = acquire_canonical_dependencies_with_retry(
            deps.clone(),
            |s| {
                Ok(if s == &f.tracked {
                    f.canonical_tracked.clone()
                } else {
                    f.canonical_benchmark.clone()
                })
            },
            |_s| {
                rereads += 1;
                Ok(if rereads <= 2 { 8 } else { 7 })
            },
        );
        assert!(retried.is_ok());
        let exhausted = acquire_canonical_dependencies_with_retry(
            deps,
            |s| {
                Ok(if s == &f.tracked {
                    f.canonical_tracked.clone()
                } else {
                    f.canonical_benchmark.clone()
                })
            },
            |_s| Ok(8),
        );
        assert_eq!(
            exhausted.unwrap_err(),
            "CanonicalDependencyRevisionExhausted"
        );
    }

    #[test]
    fn p072_observability_records_actual_counter_snapshots() {
        reset_p070_counters();
        record_private_fetch("LegacyParity");
        record_private_fetch("InteractiveRebind");
        let gtlb = Security::new(Market::Us, "GTLB");
        record_canonical_acquisition(&gtlb);
        let private = p072_private_fetch_record(p070_private_fetch_counts());
        let acquisition = p072_acquisition_record(&p070_canonical_acquisition_counts());
        assert!(private.contains("normal_bootstrap=0"));
        assert!(private.contains("legacy_parity=1"));
        assert!(private.contains("interactive_rebind=1"));
        assert!(acquisition.contains("GTLB=1"));
        reset_p070_counters();
    }

    #[test]
    fn p072_capture_mode_is_explicitly_gated() {
        assert!(
            !p072_acceptance_trace_enabled() || std::env::var_os("MOO_ACCEPTANCE_TRACE").is_some()
        );
    }

    #[test]
    fn p070_private_fetch_counter_and_canonical_acquisition_dedup() {
        reset_p070_counters();
        let counts = p070_private_fetch_counts();
        assert_eq!(
            counts.normal_bootstrap, 0,
            "NormalBootstrap private Min1 fetches must be zero"
        );
        record_private_fetch("LegacyParity");
        record_private_fetch("InteractiveRebind");
        assert_eq!(p070_private_fetch_counts().normal_bootstrap, 0);
        assert_eq!(p070_private_fetch_counts().legacy_parity, 1);
        assert_eq!(p070_private_fetch_counts().interactive_rebind, 1);
        let gtlb = Security::new(Market::Us, "GTLB");
        let igv = Security::new(Market::Us, "IGV");
        record_canonical_acquisition(&gtlb);
        record_canonical_acquisition(&igv);
        assert!(p070_canonical_acquisition_counts()
            .get("US.GTLB")
            .is_some_and(|count| *count >= 1));
        assert!(p070_canonical_acquisition_counts()
            .get("US.IGV")
            .is_some_and(|count| *count >= 1));
        reset_p070_counters();
        assert!(p070_canonical_acquisition_counts().is_empty());
    }

    #[test]
    fn p070_no_mixed_trust_negative_cases() {
        assert_eq!(
            canonical_pair_trust(true, false),
            moo_domain::CanonicalProvenanceTrust::LegacyPrivate
        );
        assert_eq!(
            canonical_pair_trust(false, true),
            moo_domain::CanonicalProvenanceTrust::LegacyPrivate
        );
        assert_eq!(
            canonical_pair_trust(true, true),
            moo_domain::CanonicalProvenanceTrust::Canonical
        );
    }

    #[test]
    fn p070_override_isolation_queries_installed_provenance() {
        let mut store = moo::rs_store::RSStore::new();
        let minute = moo_domain::MinuteIndex::try_new(0).unwrap();
        let sample = |symbol: &str, benchmark: &str| moo_domain::RS1mSample {
            symbol: moo_domain::Symbol::parse_qualified(symbol).unwrap(),
            benchmark: moo_domain::Symbol::parse_qualified(benchmark).unwrap(),
            minute_ts: moo_domain::UtcMillis::from_unix_millis(0),
            value: None,
            symbol_return: None,
            benchmark_return: None,
            status: moo_domain::RS1mSampleStatus::Valid,
            quality: Default::default(),
        };
        let policy = RsBenchmarkPolicy::default();
        let cases = [
            ("GTLB", "SPY"),
            ("NOW", "IGV"),
            ("PATH", "IGV"),
            ("ORCL", "IGV"),
        ];
        let entries = cases.iter().map(|(tracked, benchmark)| {
            let symbol = moo_domain::Symbol::parse_qualified(format!("US.{tracked}")).unwrap();
            let provenance = moo_domain::RsCanonicalProvenance {
                tracked_series_key: None,
                benchmark_series_key: None,
                tracked_revision: Default::default(),
                benchmark_revision: Default::default(),
                market_session: Some("2024-01-02".into()),
                last_completed_minute: None,
                forming_minute: None,
                calculation_version: "p070".into(),
                trust: moo_domain::CanonicalProvenanceTrust::Canonical,
            };
            let _ = &policy;
            (
                symbol,
                vec![(
                    minute,
                    sample(&format!("US.{tracked}"), &format!("US.{benchmark}")),
                )],
                provenance,
            )
        });
        store.install_multi_with_provenance(entries);
        for (tracked, benchmark) in cases {
            let symbol = moo_domain::Symbol::parse_qualified(format!("US.{tracked}")).unwrap();
            assert_eq!(
                store.provenance(&symbol).unwrap().trust,
                moo_domain::CanonicalProvenanceTrust::Canonical
            );
            assert_eq!(
                store
                    .get_sample(&symbol, minute)
                    .unwrap()
                    .benchmark
                    .as_str(),
                format!("US.{benchmark}")
            );
        }
    }

    #[test]
    fn p069_session_format_acceptance_boundaries() {
        let session = SessionId::new(MarketDate::new(2024, 1, 2));
        assert_eq!(
            MinuteIndex::from_session_timestamp(
                session,
                session.timestamp_for_index(MinuteIndex::try_new(0).unwrap())
            )
            .unwrap()
            .value(),
            0
        );
        assert_eq!(
            MinuteIndex::from_session_timestamp(
                session,
                session.timestamp_for_index(MinuteIndex::try_new(389).unwrap())
            )
            .unwrap()
            .value(),
            389
        );
        assert!(MinuteIndex::from_session_timestamp(
            session,
            UtcMillis::from_unix_millis(
                session
                    .timestamp_for_index(MinuteIndex::try_new(0).unwrap())
                    .as_unix_millis()
                    - 86_400_000
            )
        )
        .is_err());
    }
}
