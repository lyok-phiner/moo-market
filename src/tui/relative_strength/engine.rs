use std::collections::VecDeque;

use crate::Security;

use super::{
    calculator,
    config::RelativeStrengthConfig,
    model::{
        CellQuality, HeatLevel, HeatRenderCell, QuoteSample, RelativeStrengthCell,
        RelativeStrengthEngine, RelativeStrengthHeatStrip, SessionMinute,
        SymbolRelativeStrengthState, TradingDate, TradingSessionState,
    },
    quantizer, time,
};

/// Parse a price string into f64, handling formatting and whitespace.
pub fn parse_price(s: &str) -> Option<f64> {
    let trimmed = s.trim();
    if trimmed.is_empty() || trimmed == "-" || trimmed == "--" {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|v| v.is_finite())
}

impl RelativeStrengthEngine {
    pub fn new(config: RelativeStrengthConfig) -> Self {
        Self {
            benchmark: config.benchmark.clone(),
            config,
            benchmark_open: None,
            benchmark_latest_sample: None,
            symbols: std::collections::HashMap::new(),
            session: None,
            frozen: false,
        }
    }

    pub fn track_symbol(&mut self, security: Security) {
        self.symbols
            .entry(security.clone())
            .or_insert_with(|| SymbolRelativeStrengthState {
                symbol: security,
                latest_sample: None,
                completed: VecDeque::new(),
                provisional_cell: None,
            });
    }

    pub fn untrack_symbol(&mut self, security: &Security) {
        self.symbols.remove(security);
    }

    pub fn ingest_quote(
        &mut self,
        security: &Security,
        update_time: &str,
        open_price_str: &str,
        last_price_str: &str,
    ) {
        let open_price = match parse_price(open_price_str) {
            Some(v) if v > 0.0 => v,
            _ => return,
        };
        let last_price = match parse_price(last_price_str) {
            Some(v) => v,
            _ => return,
        };
        let (trading_date, session_minute) = match time::parse_update_time(update_time) {
            Some(v) => v,
            None => return,
        };

        if let Some(ref session) = self.session {
            if time::date_key(session.trading_date) != time::date_key(trading_date) {
                self.reset_for_new_session(trading_date);
            }
        } else {
            self.session = Some(TradingSessionState {
                trading_date,
                latest_completed_index: None,
            });
        }

        if self.frozen {
            if *security == self.benchmark {
                self.benchmark_latest_sample = Some(QuoteSample {
                    trading_date,
                    session_minute,
                    exchange_time_secs: 0,
                    open_price,
                    last_price,
                });
            }
            return;
        }

        let sample = QuoteSample {
            trading_date,
            session_minute,
            exchange_time_secs: 0,
            open_price,
            last_price,
        };

        if *security == self.benchmark {
            if self.benchmark_open.is_none() {
                self.benchmark_open = Some(open_price);
            }
            self.benchmark_latest_sample = Some(sample);
        } else if let Some(state) = self.symbols.get_mut(security) {
            state.latest_sample = Some(sample);
        }

        self.recompute_provisional();
    }

    pub fn on_tick(&mut self, current_session_minute: SessionMinute) {
        if self.frozen {
            return;
        }

        let (trading_date, start_index, end_index) = match &self.session {
            Some(s) => {
                if time::date_key(current_session_minute.trading_date)
                    != time::date_key(s.trading_date)
                {
                    return;
                }
                let start = s.latest_completed_index.map_or(0, |i| i + 1);
                let end = current_session_minute
                    .minute_index
                    .saturating_sub(1)
                    .min(time::LAST_SESSION_MINUTE_INDEX);
                (s.trading_date, start, end)
            }
            None => return,
        };

        for idx in start_index..=end_index {
            self.finalize_minute(trading_date, idx);
            if let Some(ref mut s) = self.session {
                s.latest_completed_index = Some(idx);
            }
        }

        if current_session_minute.minute_index >= time::LAST_SESSION_MINUTE_INDEX {
            self.frozen = true;
        }

        self.recompute_provisional();
    }

    fn finalize_minute(&mut self, trading_date: TradingDate, minute_index: u16) {
        let minute = SessionMinute {
            trading_date,
            minute_index,
        };

        let bench_sample = self.benchmark_latest_sample.clone();
        let step = self.config.level_step_pp;
        let max_cells = self.config.max_completed_minutes;

        for state in self.symbols.values_mut() {
            if state
                .completed
                .back()
                .is_some_and(|c| c.minute.minute_index == minute_index)
            {
                continue;
            }

            let cell = Self::build_cell_for_symbol_state(state, &bench_sample, step, &minute);
            state.completed.push_back(cell);
            while state.completed.len() > max_cells {
                state.completed.pop_front();
            }
        }
    }

    fn build_cell_for_symbol_state(
        state: &SymbolRelativeStrengthState,
        bench_sample: &Option<QuoteSample>,
        step: f64,
        minute: &SessionMinute,
    ) -> RelativeStrengthCell {
        let sym_sample = state.latest_sample.as_ref();

        let (sym_price, sym_open) = match sym_sample {
            Some(s) => (Some(s.last_price), Some(s.open_price)),
            None => (None, None),
        };
        let (bench_price, bench_open) = match bench_sample {
            Some(s) => (Some(s.last_price), Some(s.open_price)),
            None => (None, None),
        };

        let quality = match (sym_price, bench_price) {
            (None, _) => CellQuality::MissingSymbol,
            (_, None) => CellQuality::MissingBenchmark,
            (Some(_), Some(_)) => CellQuality::Complete,
        };

        let (value_pp, level) = match quality {
            CellQuality::Complete => {
                let rs = calculator::relative_strength(
                    sym_price.unwrap(),
                    sym_open.unwrap_or(0.0),
                    bench_price.unwrap(),
                    bench_open.unwrap_or(0.0),
                );
                match rs {
                    Some(v) => (Some(v), Some(quantizer::quantize(v, step))),
                    None => (None, None),
                }
            }
            _ => (None, None),
        };

        RelativeStrengthCell {
            minute: *minute,
            value_pp,
            level,
            quality,
        }
    }

    fn recompute_provisional(&mut self) {
        let bench_sample = self.benchmark_latest_sample.clone();
        let step = self.config.level_step_pp;
        for state in self.symbols.values_mut() {
            if state.symbol == self.benchmark {
                state.provisional_cell = Some(RelativeStrengthCell {
                    minute: SessionMinute {
                        trading_date: TradingDate {
                            year: 0,
                            month: 0,
                            day: 0,
                        },
                        minute_index: 0,
                    },
                    value_pp: Some(0.0),
                    level: Some(HeatLevel::Neutral),
                    quality: CellQuality::Complete,
                });
                continue;
            }
            state.provisional_cell = Self::build_provisional_for(state, &bench_sample, step);
        }
    }

    fn build_provisional_for(
        state: &SymbolRelativeStrengthState,
        bench_sample: &Option<QuoteSample>,
        step: f64,
    ) -> Option<RelativeStrengthCell> {
        let sym_sample = state.latest_sample.as_ref()?;
        let bench_sample = bench_sample.as_ref()?;

        let rs = calculator::relative_strength(
            sym_sample.last_price,
            sym_sample.open_price,
            bench_sample.last_price,
            bench_sample.open_price,
        )?;

        let level = quantizer::quantize(rs, step);

        Some(RelativeStrengthCell {
            minute: SessionMinute {
                trading_date: TradingDate {
                    year: 0,
                    month: 0,
                    day: 0,
                },
                minute_index: 0,
            },
            value_pp: Some(rs),
            level: Some(level),
            quality: CellQuality::Complete,
        })
    }

    pub fn strip_for(
        &self,
        security: &Security,
        visible_count: usize,
    ) -> RelativeStrengthHeatStrip {
        let state = match self.symbols.get(security) {
            Some(s) => s,
            None => {
                return RelativeStrengthHeatStrip {
                    visible_cells: Vec::new(),
                    latest_value_pp: None,
                    latest_quality: None,
                };
            }
        };

        let total_completed = state.completed.len();
        let has_provisional = state.provisional_cell.is_some();

        let start = if total_completed > visible_count {
            if has_provisional {
                total_completed.saturating_sub(visible_count.saturating_sub(1))
            } else {
                total_completed.saturating_sub(visible_count)
            }
        } else {
            0
        };

        let mut cells: Vec<HeatRenderCell> = state
            .completed
            .iter()
            .skip(start)
            .map(|c| HeatRenderCell {
                level: c.level,
                quality: c.quality,
                provisional: false,
                is_gap: c.quality != CellQuality::Complete,
            })
            .collect();

        if has_provisional {
            if cells.len() >= visible_count && !cells.is_empty() {
                cells.remove(0);
            }
            if let Some(ref prov) = state.provisional_cell {
                cells.push(HeatRenderCell {
                    level: prov.level,
                    quality: prov.quality,
                    provisional: true,
                    is_gap: false,
                });
            }
        }

        let latest_value_pp = state.provisional_cell.as_ref().and_then(|c| c.value_pp);
        let latest_quality = state.provisional_cell.as_ref().map(|c| c.quality);

        RelativeStrengthHeatStrip {
            visible_cells: cells,
            latest_value_pp,
            latest_quality,
        }
    }

    fn reset_for_new_session(&mut self, trading_date: TradingDate) {
        self.session = Some(TradingSessionState {
            trading_date,
            latest_completed_index: None,
        });
        self.benchmark_open = None;
        self.benchmark_latest_sample = None;
        self.frozen = false;
        for state in self.symbols.values_mut() {
            state.completed.clear();
            state.latest_sample = None;
            state.provisional_cell = None;
        }
    }

    pub fn is_frozen(&self) -> bool {
        self.frozen
    }

    pub fn benchmark_open(&self) -> Option<f64> {
        self.benchmark_open
    }
}

#[path = "engine_tests.rs"]
#[cfg(test)]
mod tests;
