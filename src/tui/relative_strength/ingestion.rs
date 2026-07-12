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
    pub requested: HashSet<Security>,
    pub states: HashMap<Security, RelativeStrengthSecurityState>,
    pub last_error: HashMap<Security, String>,
    pub load_state: RelativeStrengthLoadState,
    pub chart_scales: HashMap<Security, f64>,
    chart_scale_date: Option<TradingDate>,
    live_overrides: HashMap<(Security, String), MinuteCandle>,
}

impl Default for RelativeStrengthFeatureState {
    fn default() -> Self {
        Self {
            engine: RelativeStrengthEngine::new(RelativeStrengthConfig::default()),
            requested: HashSet::new(),
            states: HashMap::new(),
            last_error: HashMap::new(),
            load_state: RelativeStrengthLoadState::NotRequested,
            chart_scales: HashMap::new(),
            chart_scale_date: None,
            live_overrides: HashMap::new(),
        }
    }
}

impl RelativeStrengthFeatureState {
    pub fn new(benchmark: Security) -> Self {
        let config = RelativeStrengthConfig {
            benchmark,
            ..Default::default()
        };
        Self {
            engine: RelativeStrengthEngine::new(config),
            requested: HashSet::new(),
            states: HashMap::new(),
            last_error: HashMap::new(),
            load_state: RelativeStrengthLoadState::NotRequested,
            chart_scales: HashMap::new(),
            chart_scale_date: None,
            live_overrides: HashMap::new(),
        }
    }

    pub fn request_universe(
        &mut self,
        watchlist: impl IntoIterator<Item = Security>,
    ) -> Vec<Security> {
        let mut result = vec![self.engine.benchmark.clone()];
        for security in watchlist {
            if !result.contains(&security) {
                result.push(security);
            }
        }
        self.requested = result.iter().cloned().collect();
        self.engine
            .symbols
            .retain(|security, _| self.requested.contains(security));
        for security in &result {
            if security != &self.engine.benchmark {
                self.engine.track_symbol(security.clone());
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

    pub fn mark_reconnecting(&mut self) {
        self.load_state = RelativeStrengthLoadState::StaleLoading;
    }

    pub fn update_chart_scales(&mut self) {
        if self.chart_scale_date != self.engine.trading_date {
            self.chart_scales.clear();
            self.chart_scale_date = self.engine.trading_date;
        }
        for security in &self.requested {
            let Some(cells) = self.engine.cells_for(security) else {
                continue;
            };
            let values = cells.iter().filter_map(|cell| cell.as_ref()?.value_pp);
            let current = self
                .chart_scales
                .entry(security.clone())
                .or_insert_with(|| super::rs_scale::initial_scale(values.clone()));
            for value in values {
                *current = super::rs_scale::expand_scale(*current, value);
            }
        }
    }

    pub fn ingest_results(&mut self, results: Vec<KlineHistoryResult>) -> bool {
        let benchmark = self.engine.benchmark.clone();
        let benchmark_date = results
            .iter()
            .find(|r| r.security == benchmark)
            .and_then(latest_result_date);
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
            if result.security != benchmark
                && benchmark_date.is_some_and(|date| date != latest_date)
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
            self.engine
                .ingest_history(result.security.clone(), selected);
            let latest_value = self.engine.latest_value(&result.security);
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
        self.update_chart_scales();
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
        self.engine.ingest_update(candle);
        self.states
            .insert(view.security.clone(), RelativeStrengthSecurityState::Ready);
        self.update_chart_scales();
        true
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
