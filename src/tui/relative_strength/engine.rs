use crate::Security;

use super::calculator;
use super::model::{
    CellQuality, MinuteCandle, RelativeStrengthCell, RelativeStrengthEngine,
    RelativeStrengthSeries, RelativeStrengthWindows, RsSeriesPoint, SessionMinute,
    SymbolRelativeStrengthState, TradingDate,
};
use super::time;

fn empty_candles() -> [Option<MinuteCandle>; 390] {
    const NONE: Option<MinuteCandle> = None;
    [NONE; 390]
}

fn empty_cells() -> [Option<RelativeStrengthCell>; 390] {
    const NONE: Option<RelativeStrengthCell> = None;
    [NONE; 390]
}

fn empty_state() -> SymbolRelativeStrengthState {
    SymbolRelativeStrengthState {
        candles: empty_candles(),
        cells: empty_cells(),
    }
}

impl RelativeStrengthEngine {
    pub fn new(config: super::config::RelativeStrengthConfig) -> Self {
        Self {
            benchmark: config.benchmark.clone(),
            config,
            trading_date: None,
            benchmark_open: None,
            benchmark_candles: empty_candles(),
            symbols: std::collections::HashMap::new(),
        }
    }

    pub fn track_symbol(&mut self, security: Security) {
        self.symbols.entry(security).or_insert_with(empty_state);
    }

    pub fn untrack_symbol(&mut self, security: &Security) {
        self.symbols.remove(security);
    }

    /// Ingest initial K_1M history for a security.
    /// All candles must share the same trading_date. Mixed dates are rejected.
    /// Sorted, deduplicated by minute_index (latest wins for duplicates).
    /// Recomputes affected RS points after insertion.
    pub fn ingest_history(
        &mut self,
        security: Security,
        candles: impl IntoIterator<Item = MinuteCandle>,
    ) {
        let mut sorted: Vec<MinuteCandle> = candles
            .into_iter()
            .filter(|c| {
                c.security == security
                    && c.minute_index < 390
                    && c.open > 0.0
                    && c.open.is_finite()
                    && c.high.is_finite()
                    && c.low.is_finite()
                    && c.close.is_finite()
            })
            .collect();

        if sorted.is_empty() {
            return;
        }

        // Reject mixed trading dates
        let first_date = sorted[0].trading_date;
        if !sorted
            .iter()
            .all(|c| time::date_key(c.trading_date) == time::date_key(first_date))
        {
            return;
        }

        sorted.sort_by_key(|c| c.minute_index);
        sorted.dedup_by(|a, b| {
            if a.minute_index == b.minute_index {
                a.clone_from(b);
                true
            } else {
                false
            }
        });

        self.handle_trading_date(first_date);
        for candle in sorted {
            self.insert_candle(security.clone(), candle);
        }

        if security == self.benchmark {
            for sym in self.symbols.keys().cloned().collect::<Vec<_>>() {
                self.recompute_all_for(sym);
            }
        } else {
            self.recompute_all_for(security);
        }
    }

    /// Ingest a single incremental K_1M update.
    pub fn ingest_update(&mut self, candle: MinuteCandle) {
        if candle.minute_index >= 390
            || candle.open <= 0.0
            || !candle.open.is_finite()
            || !candle.high.is_finite()
            || !candle.low.is_finite()
            || !candle.close.is_finite()
        {
            return;
        }

        self.handle_trading_date(candle.trading_date);
        let security = candle.security.clone();
        let minute_index = candle.minute_index;
        self.insert_candle(security.clone(), candle);

        let is_bench = security == self.benchmark;
        if is_bench {
            for sym in self.symbols.keys().cloned().collect::<Vec<_>>() {
                self.recompute_cell(&sym, minute_index);
            }
        } else {
            self.recompute_cell(&security, minute_index);
        }
    }

    fn handle_trading_date(&mut self, date: TradingDate) {
        match self.trading_date {
            Some(current) if time::date_key(current) != time::date_key(date) => {
                self.reset_for_date(date);
            }
            None => {
                self.trading_date = Some(date);
            }
            _ => {}
        }
    }

    fn insert_candle(&mut self, security: Security, candle: MinuteCandle) {
        let idx = candle.minute_index as usize;
        if security == self.benchmark {
            self.benchmark_candles[idx] = Some(candle);
            if idx == 0 {
                if let Some(ref c) = self.benchmark_candles[0] {
                    if !c.is_blank {
                        self.benchmark_open = Some(c.open);
                    }
                }
            }
        } else {
            let state = self.symbols.entry(security).or_insert_with(empty_state);
            state.candles[idx] = Some(candle);
        }
    }

    fn recompute_all_for(&mut self, security: Security) {
        if security == self.benchmark {
            for idx in 0..390 {
                if self.benchmark_candles[idx].is_some() {
                    for sym in self.symbols.keys().cloned().collect::<Vec<_>>() {
                        self.recompute_cell(&sym, idx as u16);
                    }
                }
            }
            return;
        }
        let copy = self.symbols.get(&security).cloned();
        if let Some(state) = copy {
            for idx in 0..390 {
                if state.candles[idx].is_some() {
                    self.recompute_cell(&security, idx as u16);
                }
            }
        }
    }

    fn recompute_cell(&mut self, security: &Security, minute_index: u16) {
        let idx = minute_index as usize;
        if idx >= 390 {
            return;
        }

        let is_bench = *security == self.benchmark;
        let state = self.symbols.get_mut(security);
        if state.is_none() && !is_bench {
            return;
        }

        let sym_candle = if is_bench {
            self.benchmark_candles[idx].as_ref()
        } else {
            state.as_ref().and_then(|s| s.candles[idx].as_ref())
        };
        let bench_candle = self.benchmark_candles[idx].as_ref();

        let quality = match (sym_candle, bench_candle) {
            (None, None) => CellQuality::MissingBoth,
            (None, Some(_)) => CellQuality::MissingSymbol,
            (Some(_), None) => CellQuality::MissingBenchmark,
            (Some(s), Some(b)) => {
                if s.is_blank || b.is_blank {
                    CellQuality::Blank
                } else {
                    CellQuality::Complete
                }
            }
        };

        let value_pp = if quality == CellQuality::Complete {
            let (sc, bc) = (sym_candle.unwrap(), bench_candle.unwrap());
            let sym_open = if is_bench {
                self.benchmark_candles[0]
                    .as_ref()
                    .filter(|c| !c.is_blank)
                    .map(|c| c.open)
            } else {
                state
                    .as_ref()
                    .and_then(|s| s.candles[0].as_ref())
                    .filter(|c| !c.is_blank)
                    .map(|c| c.open)
            };
            let bench_open = self.benchmark_open;
            sym_open.and_then(|so| {
                bench_open.and_then(|bo| calculator::relative_strength(sc.close, so, bc.close, bo))
            })
        } else if is_bench && sym_candle.is_some() {
            Some(0.0)
        } else {
            None
        };

        let date = self.trading_date.unwrap_or(TradingDate {
            year: 0,
            month: 0,
            day: 0,
        });
        let cell = RelativeStrengthCell {
            minute: SessionMinute {
                trading_date: date,
                minute_index,
            },
            value_pp,
            quality,
        };

        if let Some(s) = self.symbols.get_mut(security) {
            s.cells[idx] = Some(cell);
        }
    }

    pub fn strip_for(&self, security: &Security, visible_count: usize) -> RelativeStrengthSeries {
        let Some(state) = self.symbols.get(security) else {
            return RelativeStrengthSeries {
                visible_cells: Vec::new(),
                latest_value_pp: None,
            };
        };
        let Some(highest) = state.cells.iter().rposition(Option::is_some) else {
            return RelativeStrengthSeries {
                visible_cells: Vec::new(),
                latest_value_pp: None,
            };
        };
        let start = (highest + 1).saturating_sub(visible_count);
        let visible_cells = (start..=highest)
            .map(|index| match state.cells[index].as_ref() {
                Some(cell) => RsSeriesPoint {
                    value_pp: cell.value_pp,
                    quality: cell.quality,
                    is_gap: cell.quality != CellQuality::Complete,
                },
                None => RsSeriesPoint {
                    value_pp: None,
                    quality: CellQuality::MissingBoth,
                    is_gap: true,
                },
            })
            .collect();
        RelativeStrengthSeries {
            visible_cells,
            latest_value_pp: state.cells[highest].as_ref().and_then(|cell| cell.value_pp),
        }
    }

    pub fn rolling_windows(&self, security: &Security) -> RelativeStrengthWindows {
        let Some(state) = self.symbols.get(security) else {
            crate::tui::diagnostics::emit(
                "engine_compute",
                Some(format!(
                    "subject={} benchmark={} unavailable",
                    crate::api::helpers::format_symbol(security),
                    crate::api::helpers::format_symbol(&self.benchmark)
                )),
            );
            return RelativeStrengthWindows::default();
        };
        let latest = (0..390).rev().find(|index| {
            state.candles[*index]
                .as_ref()
                .is_some_and(|candle| !candle.is_blank)
                && self.benchmark_candles[*index]
                    .as_ref()
                    .is_some_and(|candle| !candle.is_blank)
        });
        let Some(latest) = latest else {
            crate::tui::diagnostics::emit(
                "engine_compute",
                Some(format!(
                    "subject={} benchmark={} unavailable",
                    crate::api::helpers::format_symbol(security),
                    crate::api::helpers::format_symbol(&self.benchmark)
                )),
            );
            return RelativeStrengthWindows::default();
        };
        crate::tui::diagnostics::emit(
            "rs_window_source",
            Some(format!(
                "subject={} configured_benchmark={} engine_benchmark={} subject_series_security={} benchmark_series_security={} subject_sample_count={} benchmark_sample_count={} subject_last_timestamp={:?} benchmark_last_timestamp={:?}",
                crate::api::helpers::format_symbol(security),
                crate::api::helpers::format_symbol(&self.benchmark),
                crate::api::helpers::format_symbol(&self.benchmark),
                crate::api::helpers::format_symbol(security),
                crate::api::helpers::format_symbol(&self.benchmark),
                state.candles.iter().flatten().count(),
                self.benchmark_candles.iter().flatten().count(),
                state.candles[latest].as_ref().map(|c| c.minute_index),
                self.benchmark_candles[latest].as_ref().map(|c| c.minute_index),
            )),
        );
        RelativeStrengthWindows {
            current_pp: state.cells[latest].as_ref().and_then(|cell| cell.value_pp),
            rs_1m_pp: self.rolling_window_at(state, latest, 1),
            rs_5m_pp: self.rolling_window_at(state, latest, 5),
            rs_15m_pp: self.rolling_window_at(state, latest, 15),
            rs_30m_pp: self.rolling_window_at(state, latest, 30),
            rs_60m_pp: self.rolling_window_at(state, latest, 60),
        }
    }

    fn rolling_window_at(
        &self,
        state: &SymbolRelativeStrengthState,
        latest: usize,
        window: usize,
    ) -> Option<f64> {
        let start = latest.checked_sub(window)?;
        let symbol_current = state.candles[latest].as_ref()?;
        let symbol_start = state.candles[start].as_ref()?;
        let benchmark_current = self.benchmark_candles[latest].as_ref()?;
        let benchmark_start = self.benchmark_candles[start].as_ref()?;
        if [
            symbol_current,
            symbol_start,
            benchmark_current,
            benchmark_start,
        ]
        .iter()
        .any(|candle| candle.is_blank)
        {
            return None;
        }
        calculator::rolling_relative_strength(
            symbol_current.close,
            symbol_start.close,
            benchmark_current.close,
            benchmark_start.close,
        )
    }

    pub fn latest_value(&self, security: &Security) -> Option<f64> {
        let state = self.symbols.get(security)?;
        state.cells.iter().rev().find_map(|c| c.as_ref()?.value_pp)
    }

    pub fn trading_date(&self) -> Option<TradingDate> {
        self.trading_date
    }

    fn reset_for_date(&mut self, date: TradingDate) {
        self.trading_date = Some(date);
        self.benchmark_open = None;
        self.benchmark_candles = empty_candles();
        for state in self.symbols.values_mut() {
            state.candles = empty_candles();
            state.cells = empty_cells();
        }
    }
}

#[path = "engine_tests.rs"]
#[cfg(test)]
mod tests;
