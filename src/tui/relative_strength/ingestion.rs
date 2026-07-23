use std::collections::{HashMap, HashSet};

use crate::{
    ipc::{KlineCandleView, KlineHistoryResult, KlineHistoryStatus},
    KlinePeriod, Market, Security,
};

use super::{MinuteCandle, RelativeStrengthConfig, RelativeStrengthEngine, TradingDate};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KlineConversionError {
    UnsupportedPeriod,
    UnsupportedMarket,
    MalformedTimeKey,
    InvalidOhlc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelativeStrengthLoadState {
    NotRequested,
    Loading,
    Ready,
    Partial,
    Failed,
    StaleLoading,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelativeStrengthSecurityState {
    Loading,
    Ready,
    SubscriptionFailed,
    GetKlFailed,
    MalformedResponse,
    SecurityMismatch,
    IntervalMismatch,
    ConversionFailed,
    DateMisaligned,
}

#[derive(Debug, Clone)]
pub struct RelativeStrengthFeatureState {
    pub engine: RelativeStrengthEngine,
    pub engines: HashMap<Security, RelativeStrengthEngine>,
    pub requested: HashSet<Security>,
    pub subject_benchmarks: HashMap<Security, Security>,
    pub states: HashMap<Security, RelativeStrengthSecurityState>,
    pub last_error: HashMap<Security, String>,
    pub load_state: RelativeStrengthLoadState,
    live_overrides: HashMap<(Security, String), MinuteCandle>,
    subject_history: HashMap<Security, Vec<MinuteCandle>>,
    assignment_generation: u64,
}

impl Default for RelativeStrengthFeatureState {
    fn default() -> Self {
        Self {
            engine: RelativeStrengthEngine::new(RelativeStrengthConfig::default()),
            engines: HashMap::new(),
            requested: HashSet::new(),
            subject_benchmarks: HashMap::new(),
            states: HashMap::new(),
            last_error: HashMap::new(),
            load_state: RelativeStrengthLoadState::NotRequested,
            live_overrides: HashMap::new(),
            subject_history: HashMap::new(),
            assignment_generation: 0,
        }
    }
}

impl RelativeStrengthFeatureState {
    pub fn invalidate_subject(&mut self, subject: &Security) {
        self.states
            .insert(subject.clone(), RelativeStrengthSecurityState::Loading);
        self.live_overrides
            .retain(|(security, _), _| security != subject);
        let mut cached = Vec::new();
        for engine in self.engines.values() {
            if let Some(state) = engine.symbols.get(subject) {
                cached.extend(state.candles.iter().filter_map(Clone::clone));
            }
        }
        if !cached.is_empty() {
            cached.sort_by_key(|candle| candle.minute_index);
            cached.dedup_by_key(|candle| candle.minute_index);
            self.subject_history.insert(subject.clone(), cached);
        }
        for engine in self.engines.values_mut() {
            engine.untrack_symbol(subject);
        }
        self.engine.untrack_symbol(subject);
        self.load_state = RelativeStrengthLoadState::StaleLoading;
    }

    pub fn new(benchmark: Security) -> Self {
        let config = RelativeStrengthConfig {
            benchmark,
            ..Default::default()
        };
        Self {
            engine: RelativeStrengthEngine::new(config),
            engines: HashMap::new(),
            requested: HashSet::new(),
            subject_benchmarks: HashMap::new(),
            states: HashMap::new(),
            last_error: HashMap::new(),
            load_state: RelativeStrengthLoadState::NotRequested,
            live_overrides: HashMap::new(),
            subject_history: HashMap::new(),
            assignment_generation: 0,
        }
    }

    pub fn set_assignment_generation(&mut self, generation: u64) {
        self.assignment_generation = generation;
    }

    pub fn feature_state_id(&self) -> u64 {
        crate::tui::diagnostics::object_id(self)
    }

    pub fn engine_id_for_subject(&self, security: &Security) -> u64 {
        self.engine_for_subject(security)
            .map(crate::tui::diagnostics::object_id)
            .unwrap_or(0)
    }

    pub fn request_universe(
        &mut self,
        watchlist: impl IntoIterator<Item = Security>,
    ) -> Vec<Security> {
        self.request_universe_with_benchmarks(watchlist, std::iter::empty())
    }

    pub fn request_universe_with_benchmarks(
        &mut self,
        watchlist: impl IntoIterator<Item = Security>,
        assignments: impl IntoIterator<Item = (Security, Security)>,
    ) -> Vec<Security> {
        self.subject_benchmarks = assignments.into_iter().collect();
        for (subject, benchmark) in &self.subject_benchmarks {
            self.engines.entry(benchmark.clone()).or_insert_with(|| {
                RelativeStrengthEngine::new(RelativeStrengthConfig {
                    benchmark: benchmark.clone(),
                    ..Default::default()
                })
            });
            crate::tui::diagnostics::emit(
                "rs_engine_bind",
                Some(format!(
                    "subject={} configured_benchmark={} resolved_engine_benchmark={} assignment_generation={} engine_id={} feature_state_id={} trace_id={}",
                    crate::api::helpers::format_symbol(subject),
                    crate::api::helpers::format_symbol(benchmark),
                    crate::api::helpers::format_symbol(benchmark),
                    self.assignment_generation,
                    self.engines.get(benchmark).map(crate::tui::diagnostics::object_id::<RelativeStrengthEngine>).unwrap_or(0),
                    self.feature_state_id(),
                    crate::tui::diagnostics::trace_id(&crate::api::helpers::format_symbol(subject), &crate::api::helpers::format_symbol(benchmark), self.assignment_generation)
                )),
            );
        }
        let watchlist: Vec<Security> = watchlist.into_iter().collect();
        self.subject_benchmarks
            .retain(|subject, _| watchlist.contains(subject));
        let mut required_benchmarks = self
            .subject_benchmarks
            .values()
            .cloned()
            .collect::<Vec<_>>();
        if watchlist
            .iter()
            .any(|subject| !self.subject_benchmarks.contains_key(subject))
        {
            required_benchmarks.push(self.engine.benchmark.clone());
        }
        required_benchmarks.sort();
        required_benchmarks.dedup();
        self.engines
            .retain(|benchmark, _| required_benchmarks.contains(benchmark));
        for benchmark in &required_benchmarks {
            self.engines.entry(benchmark.clone()).or_insert_with(|| {
                RelativeStrengthEngine::new(RelativeStrengthConfig {
                    benchmark: benchmark.clone(),
                    ..Default::default()
                })
            });
        }
        let mut result = required_benchmarks.clone();
        for security in watchlist {
            if !result.contains(&security) {
                result.push(security);
            }
        }
        result.dedup();
        self.requested = result.iter().cloned().collect();
        for engine in self.engines.values_mut() {
            engine
                .symbols
                .retain(|security, _| self.requested.contains(security));
        }
        for security in &result {
            for engine in self.engines.values_mut() {
                if engine.benchmark != *security {
                    engine.track_symbol(security.clone());
                }
            }
            self.states
                .insert(security.clone(), RelativeStrengthSecurityState::Loading);
        }
        self.load_state = if matches!(
            self.load_state,
            RelativeStrengthLoadState::Ready | RelativeStrengthLoadState::Partial
        ) {
            RelativeStrengthLoadState::StaleLoading
        } else {
            RelativeStrengthLoadState::Loading
        };
        result
    }

    pub fn replay_subject_history(&mut self) {
        let histories: Vec<_> = self
            .subject_history
            .iter()
            .map(|(security, candles)| (security.clone(), candles.clone()))
            .collect();
        for (security, candles) in histories {
            let benchmark = self.subject_benchmarks.get(&security).cloned();
            if let Some(benchmark) = benchmark {
                if let Some(engine) = self.engines.get_mut(&benchmark) {
                    for candle in candles {
                        engine.ingest_history(security.clone(), [candle]);
                    }
                }
            }
        }
    }

    pub fn mark_reconnecting(&mut self) {
        self.load_state = RelativeStrengthLoadState::StaleLoading;
    }

    pub fn ingest_results(&mut self, results: Vec<KlineHistoryResult>) -> bool {
        let default_benchmark = self.engine.benchmark.clone();
        let benchmark_dates: HashMap<Security, TradingDate> = results
            .iter()
            .filter_map(|result| {
                latest_result_date(result).map(|date| (result.security.clone(), date))
            })
            .collect();
        let mut changed = false;
        for result in results {
            if !self.requested.contains(&result.security) {
                continue;
            }
            if !matches!(
                result.status,
                KlineHistoryStatus::Ready | KlineHistoryStatus::AlreadyReady
            ) {
                self.states
                    .insert(result.security.clone(), map_status(&result.status));
                if let Some(message) = result.message {
                    self.last_error.insert(result.security, message);
                }
                continue;
            }
            let mut candles = Vec::new();
            let mut conversion_failed = false;
            for view in &result.candles {
                match kline_view_to_minute_candle(view) {
                    Ok(Some(candle)) => candles.push((view.time_key.clone(), candle)),
                    Ok(None) => {}
                    Err(err) => {
                        conversion_failed = true;
                        self.last_error
                            .insert(result.security.clone(), format!("{err:?}"));
                    }
                }
            }
            if conversion_failed {
                tracing::warn!(
                    security = %crate::api::helpers::format_symbol(&result.security),
                    ipc_candle_count = result.candles.len(),
                    accepted_count = candles.len(),
                    "TUI K_1M conversion failed"
                );
                self.states.insert(
                    result.security.clone(),
                    RelativeStrengthSecurityState::ConversionFailed,
                );
                continue;
            }
            let Some(latest_date) = candles
                .iter()
                .map(|(_, c)| c.trading_date)
                .max_by_key(date_key)
            else {
                self.states.insert(
                    result.security.clone(),
                    RelativeStrengthSecurityState::Ready,
                );
                continue;
            };
            let benchmark = self
                .subject_benchmarks
                .get(&result.security)
                .unwrap_or(&default_benchmark);
            if result.security != *benchmark
                && benchmark_dates
                    .get(benchmark)
                    .is_some_and(|date| *date != latest_date)
            {
                self.states.insert(
                    result.security,
                    RelativeStrengthSecurityState::DateMisaligned,
                );
                continue;
            }
            let accepted_rth_count = candles.len();
            let mut selected: Vec<MinuteCandle> = candles
                .into_iter()
                .filter(|(_, c)| c.trading_date == latest_date)
                .map(|(key, candle)| {
                    self.live_overrides
                        .get(&(result.security.clone(), key))
                        .cloned()
                        .unwrap_or(candle)
                })
                .collect();
            selected.sort_by_key(|c| c.minute_index);
            let selected_count = selected.len();
            let minute_zero = selected.iter().any(|c| c.minute_index == 0);
            let target_benchmark = self
                .subject_benchmarks
                .get(&result.security)
                .cloned()
                .or_else(|| {
                    self.engines
                        .contains_key(&result.security)
                        .then_some(result.security.clone())
                })
                .unwrap_or(default_benchmark.clone());
            if target_benchmark == self.engine.benchmark {
                self.engine
                    .ingest_history(result.security.clone(), selected.clone());
            }
            if let Some(engine) = self.engines.get_mut(&target_benchmark) {
                engine.ingest_history(result.security.clone(), selected.clone());
                crate::tui::diagnostics::emit(
                    "rs_history_replay",
                    Some(format!(
                        "security={} role={} target_engine_benchmark={} engine_id={} bar_count={} generation={}",
                        crate::api::helpers::format_symbol(&result.security),
                        if result.security == target_benchmark { "benchmark" } else { "subject" },
                        crate::api::helpers::format_symbol(&target_benchmark),
                        engine as *const _ as usize,
                        selected.len(),
                        self.assignment_generation
                    )),
                );
            }
            let latest_value = self.latest_value(&result.security);
            tracing::info!(
                security = %crate::api::helpers::format_symbol(&result.security),
                ipc_candle_count = result.candles.len(),
                accepted_rth_count,
                selected_count,
                selected_date = ?latest_date,
                minute_zero,
                latest_value,
                "TUI relative-strength history ingestion summary"
            );
            self.states
                .insert(result.security, RelativeStrengthSecurityState::Ready);
            changed = true;
        }
        let ready = self
            .states
            .values()
            .filter(|s| **s == RelativeStrengthSecurityState::Ready)
            .count();
        self.load_state = if ready == self.requested.len() {
            RelativeStrengthLoadState::Ready
        } else if ready > 0 {
            RelativeStrengthLoadState::Partial
        } else {
            RelativeStrengthLoadState::Failed
        };
        changed
    }

    pub fn ingest_update(&mut self, view: &KlineCandleView) -> bool {
        if !self.requested.contains(&view.security) {
            return false;
        }
        let Ok(Some(candle)) = kline_view_to_minute_candle(view) else {
            return false;
        };
        self.live_overrides.insert(
            (view.security.clone(), view.time_key.clone()),
            candle.clone(),
        );
        let target_benchmark = self
            .subject_benchmarks
            .get(&view.security)
            .cloned()
            .or_else(|| {
                self.engines
                    .contains_key(&view.security)
                    .then_some(view.security.clone())
            })
            .unwrap_or_else(|| self.engine.benchmark.clone());
        if target_benchmark == self.engine.benchmark {
            self.engine.ingest_update(candle.clone());
        }
        if let Some(engine) = self.engines.get_mut(&target_benchmark) {
            engine.ingest_update(candle.clone());
            crate::tui::diagnostics::emit(
                "rs_live_ingest",
                Some(format!(
                    "security={} role={} target_engine_benchmark={} engine_id={} generation={}",
                    crate::api::helpers::format_symbol(&view.security),
                    if view.security == target_benchmark {
                        "benchmark"
                    } else {
                        "subject"
                    },
                    crate::api::helpers::format_symbol(&target_benchmark),
                    engine as *const _ as usize,
                    self.assignment_generation
                )),
            );
        }
        self.states
            .insert(view.security.clone(), RelativeStrengthSecurityState::Ready);
        true
    }

    pub fn latest_value(&self, security: &Security) -> Option<f64> {
        let engine = self.engine_for_subject(security)?;
        engine.latest_value(security)
    }

    pub fn rolling_windows(
        &self,
        security: &Security,
    ) -> crate::tui::relative_strength::RelativeStrengthWindows {
        self.engine_for_subject(security)
            .map_or_else(Default::default, |engine| {
                let windows = engine.rolling_windows(security);
                let benchmark = self
                    .subject_benchmarks
                    .get(security)
                    .unwrap_or(&engine.benchmark);
                let subject_label = crate::api::helpers::format_symbol(security);
                let benchmark_label = crate::api::helpers::format_symbol(benchmark);
                let trace = crate::tui::diagnostics::trace_id(&subject_label, &benchmark_label, 0);
                crate::tui::diagnostics::emit_rs(
                    "engine_compute",
                    Some(trace),
                    Some(subject_label),
                    Some(benchmark_label),
                    0,
                    0,
                    0,
                    engine as *const _ as usize as u64,
                    windows,
                    Some("production RelativeStrengthEngine::rolling_windows".into()),
                );
                windows
            })
    }

    pub fn engine_benchmark_for_subject(&self, security: &Security) -> Option<&Security> {
        self.engine_for_subject(security)
            .map(|engine| &engine.benchmark)
    }

    fn engine_for_subject(&self, security: &Security) -> Option<&RelativeStrengthEngine> {
        match self.subject_benchmarks.get(security) {
            Some(benchmark) => self.engines.get(benchmark),
            None => self
                .engines
                .get(&self.engine.benchmark)
                .or(Some(&self.engine)),
        }
    }
}

fn map_status(status: &KlineHistoryStatus) -> RelativeStrengthSecurityState {
    match status {
        KlineHistoryStatus::Ready | KlineHistoryStatus::AlreadyReady => {
            RelativeStrengthSecurityState::Ready
        }
        KlineHistoryStatus::SubscriptionFailed => RelativeStrengthSecurityState::SubscriptionFailed,
        KlineHistoryStatus::GetKlFailed => RelativeStrengthSecurityState::GetKlFailed,
        KlineHistoryStatus::MalformedResponse => RelativeStrengthSecurityState::MalformedResponse,
        KlineHistoryStatus::SecurityMismatch => RelativeStrengthSecurityState::SecurityMismatch,
        KlineHistoryStatus::IntervalMismatch => RelativeStrengthSecurityState::IntervalMismatch,
        KlineHistoryStatus::Internal => RelativeStrengthSecurityState::ConversionFailed,
    }
}

fn latest_result_date(result: &KlineHistoryResult) -> Option<TradingDate> {
    result
        .candles
        .iter()
        .filter_map(|view| kline_view_to_minute_candle(view).ok().flatten())
        .map(|c| c.trading_date)
        .max_by_key(date_key)
}
fn date_key(date: &TradingDate) -> u32 {
    u32::from(date.year) * 10_000 + u32::from(date.month) * 100 + u32::from(date.day)
}

pub fn kline_view_to_minute_candle(
    view: &KlineCandleView,
) -> Result<Option<MinuteCandle>, KlineConversionError> {
    if view.period != KlinePeriod::Min1 {
        return Err(KlineConversionError::UnsupportedPeriod);
    }
    if view.security.market != Market::Us {
        return Err(KlineConversionError::UnsupportedMarket);
    }
    if ![view.open, view.high, view.low, view.close]
        .iter()
        .all(|v| v.is_finite() && *v > 0.0)
    {
        return Err(KlineConversionError::InvalidOhlc);
    }
    let (date, time) = view
        .time_key
        .split_once(' ')
        .ok_or(KlineConversionError::MalformedTimeKey)?;
    let mut d = date.split('-');
    let year = d
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or(KlineConversionError::MalformedTimeKey)?;
    let month = d
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or(KlineConversionError::MalformedTimeKey)?;
    let day = d
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or(KlineConversionError::MalformedTimeKey)?;
    if d.next().is_some() {
        return Err(KlineConversionError::MalformedTimeKey);
    }
    let mut t = time.split(':');
    let hour: u16 = t
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or(KlineConversionError::MalformedTimeKey)?;
    let minute: u16 = t
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or(KlineConversionError::MalformedTimeKey)?;
    let second: u16 = t
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or(KlineConversionError::MalformedTimeKey)?;
    if t.next().is_some() || hour > 23 || minute > 59 || second > 59 {
        return Err(KlineConversionError::MalformedTimeKey);
    }
    let total = hour * 60 + minute;
    // OpenD GetKL labels US one-minute bars by bar-end time (09:31..16:00).
    // Retain 09:30 compatibility for synthetic/older inputs, but production
    // snapshots map 09:31 to index 0 and 16:00 to index 389.
    let minute_index = match total {
        570 => 0,
        571..=960 => total - 571,
        _ => return Ok(None),
    };
    Ok(Some(MinuteCandle {
        security: view.security.clone(),
        trading_date: TradingDate { year, month, day },
        minute_index,
        open: view.open,
        high: view.high,
        low: view.low,
        close: view.close,
        volume: view.volume,
        is_blank: view.is_blank,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::relative_strength::RelativeStrengthWindows;

    #[test]
    fn selected_benchmark_never_falls_back_to_default_engine() {
        let subject = Security::new(Market::Us, "AAPL");
        let qqq = Security::new(Market::Us, "QQQ");
        let cibr = Security::new(Market::Us, "CIBR");
        let mut state = RelativeStrengthFeatureState::new(qqq.clone());
        state
            .request_universe_with_benchmarks([subject.clone()], [(subject.clone(), cibr.clone())]);
        assert!(state.engines.contains_key(&cibr));
        state.engines.remove(&cibr);
        assert_eq!(state.latest_value(&subject), None);
        assert_eq!(
            state.rolling_windows(&subject),
            RelativeStrengthWindows::default()
        );
    }
}
