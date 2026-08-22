use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

pub const RANK_DIRECTION_DISPLAY_DURATION: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RankDirection {
    Up,
    Down,
}

impl RankDirection {
    pub fn indicator(self) -> &'static str {
        match self {
            Self::Up => "↑",
            Self::Down => "↓",
        }
    }
}

use moo::Security;

/// What should happen when the user presses Enter on this ETF row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EtfNavigationTarget {
    /// Open the generic Stock Detail page for the ETF itself.
    StockDetail,
    /// Open the Sector Detail page for the represented industry.
    /// Carries the expected industry name to resolve against the industry monitor data.
    SectorDetail {
        /// Expected MooMoo industry name (e.g., "Software & IT Services").
        industry_name: &'static str,
    },
}

/// One ETF ranking row.
#[derive(Debug, Clone, PartialEq)]
pub struct EtfMarketRow {
    pub security: Security,
    pub symbol: String,
    pub last_price: String,
    pub change_rate: String,
    /// R3M-005 — passthrough for rendering; never used for ranking.
    pub rolling_3m_pct: Option<f64>,
    /// Parsed numeric change rate for sorting; `f64::NAN` if unavailable.
    pub change_rate_f64: f64,
    pub name: String,
    /// What Enter does on this row.
    pub navigation_target: EtfNavigationTarget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RankMovementState {
    direction: RankDirection,
    accumulated_movement: i32,
    changed_at: Instant,
}

/// Current ETF ranking state.
#[derive(Debug, Clone)]
pub struct EtfMarketState {
    /// All known ETF securities (authoritative membership).
    pub members: Vec<Security>,
    /// Cached quote data keyed by canonical Security.
    pub quotes: HashMap<Security, EtfQuoteView>,
    /// Whether a refresh/membership fetch is in progress.
    pub loading: bool,
    /// Bounded error string, if any.
    pub error: Option<String>,
    /// Keyboard-selected ETF Benchmark row in the current sorted presentation.
    /// This is TUI-local presentation/input state and is not part of the data model.
    pub selected_index: Option<usize>,
    previous_ranks: HashMap<Security, u32>,
    /// Authoritative, identity-keyed presentation state. This is the sole
    /// owner of direction, accumulation, and display lifetime.
    rank_movement_states: HashMap<Security, RankMovementState>,
}

#[derive(Debug, Clone)]
pub struct EtfQuoteView {
    pub last_price: Option<String>,
    pub change_rate: Option<String>,
    pub change_rate_f64: Option<f64>,
    pub name: Option<String>,
    /// R3M-004 — valid Rolling 3-Minute percentage from `SymbolView`.
    /// Not part of ranking/ordering.
    pub rolling_3m_pct: Option<f64>,
}

impl Default for EtfMarketState {
    fn default() -> Self {
        Self {
            members: Vec::new(),
            quotes: HashMap::new(),
            loading: true,
            error: None,
            selected_index: None,
            previous_ranks: HashMap::new(),
            rank_movement_states: HashMap::new(),
        }
    }
}

impl EtfMarketState {
    /// Compute the unified ranking list, sorted descending by change_percent.
    /// Positive, zero, and negative values share one list. Missing changes placed last.
    /// Cached set of approved ETF codes, built once.
    fn approved_codes() -> std::collections::HashSet<&'static str> {
        moo::etf_manifest::APPROVED_ETF_CODES
            .iter()
            .copied()
            .collect()
    }

    /// Determine the navigation target for a security.
    fn navigation_target(security: &Security) -> EtfNavigationTarget {
        let approved = Self::approved_codes();
        if approved.contains(security.code.as_str()) {
            let industry_name =
                moo::etf_manifest::etf_industry_name(&security.code).unwrap_or("(unknown)");
            EtfNavigationTarget::SectorDetail { industry_name }
        } else {
            EtfNavigationTarget::StockDetail
        }
    }

    #[cfg(debug_assertions)]
    pub(crate) fn with_members(members: Vec<Security>) -> Self {
        Self {
            members,
            ..Default::default()
        }
    }

    pub fn unified(&self) -> Vec<EtfMarketRow> {
        self.unified_at()
    }

    fn unified_at(&self) -> Vec<EtfMarketRow> {
        let mut rows: Vec<EtfMarketRow> = self
            .members
            .iter()
            .filter_map(|security| {
                let qv = self.quotes.get(security)?;
                Some(EtfMarketRow {
                    security: security.clone(),
                    symbol: crate::tui::display_code::display_security(security),
                    last_price: qv.last_price.clone().unwrap_or_else(|| "--".to_string()),
                    change_rate: qv.change_rate.clone().unwrap_or_else(|| "--".to_string()),
                    rolling_3m_pct: qv.rolling_3m_pct,
                    change_rate_f64: qv.change_rate_f64.unwrap_or(f64::NAN),
                    name: qv.name.clone().unwrap_or_else(|| security.code.clone()),
                    navigation_target: Self::navigation_target(security),
                })
            })
            .collect();
        rows.sort_by(|a, b| {
            let a_valid = a.change_rate_f64.is_finite();
            let b_valid = b.change_rate_f64.is_finite();
            match (a_valid, b_valid) {
                (true, true) => b
                    .change_rate_f64
                    .partial_cmp(&a.change_rate_f64)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.security.code.cmp(&b.security.code)),
                (true, false) => std::cmp::Ordering::Less,
                (false, true) => std::cmp::Ordering::Greater,
                (false, false) => a.security.code.cmp(&b.security.code),
            }
        });
        rows
    }

    /// Reconcile presentation-only movement against the prior sorted ETF order.
    pub fn update_rank_movements(&mut self) {
        self.update_rank_movements_at(Instant::now());
    }

    pub fn update_rank_movements_at(&mut self, now: Instant) {
        let member_set = self.member_set();
        self.rank_movement_states.retain(|security, _| {
            if !member_set.contains(security) {
                #[cfg(debug_assertions)]
                tracing::debug!(etf = %security.code, reason = "StateRemoved", "ETF movement state removed");
                return false;
            }
            true
        });
        self.previous_ranks
            .retain(|security, _| member_set.contains(security));
        let current = self
            .unified_at()
            .into_iter()
            .enumerate()
            .map(|(index, row)| (row.security, (index + 1) as u32))
            .collect::<HashMap<_, _>>();
        let previous = std::mem::take(&mut self.previous_ranks);
        for (security, &rank) in &current {
            let Some(&old_rank) = previous.get(security) else {
                continue;
            };
            if old_rank == rank {
                continue;
            }
            let (direction, delta) = if old_rank > rank {
                (RankDirection::Up, (old_rank - rank) as i32)
            } else {
                (RankDirection::Down, -((rank - old_rank) as i32))
            };
            let state =
                self.rank_movement_states
                    .entry(security.clone())
                    .or_insert(RankMovementState {
                        direction,
                        accumulated_movement: 0,
                        changed_at: now,
                    });
            let was_active = now.duration_since(state.changed_at) < RANK_DIRECTION_DISPLAY_DURATION;
            if state.direction == direction && was_active {
                state.accumulated_movement += delta;
                #[cfg(debug_assertions)]
                tracing::debug!(etf = %security.code, direction = direction.indicator(), movement = state.accumulated_movement, changed_at = ?state.changed_at, elapsed = ?now.duration_since(state.changed_at), reason = "MovementAccumulated", "ETF movement updated");
            } else {
                state.direction = direction;
                state.accumulated_movement = delta;
                #[cfg(debug_assertions)]
                tracing::debug!(etf = %security.code, direction = direction.indicator(), movement = delta, changed_at = ?state.changed_at, elapsed = ?now.duration_since(state.changed_at), reason = "RankChanged", "ETF movement created or replaced");
            }
            state.changed_at = now;
        }
        self.previous_ranks = current;
        let expired: Vec<_> = self
            .rank_movement_states
            .iter()
            .filter(|(_, state)| {
                now.duration_since(state.changed_at) >= RANK_DIRECTION_DISPLAY_DURATION
            })
            .map(|(security, _)| security.clone())
            .collect();
        for security in expired {
            #[cfg(debug_assertions)]
            if let Some(state) = self.rank_movement_states.remove(&security) {
                tracing::debug!(etf = %security.code, direction = state.direction.indicator(), movement = state.accumulated_movement, changed_at = ?state.changed_at, elapsed = ?now.duration_since(state.changed_at), reason = "TimerExpired", "ETF movement expired");
            }
            #[cfg(not(debug_assertions))]
            {
                self.rank_movement_states.remove(&security);
            }
        }
    }

    pub fn active_rank_movement_for(
        &self,
        security: &Security,
        now: Instant,
    ) -> Option<(RankDirection, i32)> {
        self.rank_movement_states
            .get(security)
            .filter(|state| now.duration_since(state.changed_at) < RANK_DIRECTION_DISPLAY_DURATION)
            .map(|state| (state.direction, state.accumulated_movement))
    }

    /// Return the set of ETF member Security values for RS exclusion.
    pub fn member_set(&self) -> std::collections::HashSet<Security> {
        self.members.iter().cloned().collect()
    }

    /// Apply a daemon-cached quote for a known ETF. This is presentation-state
    /// hydration only; it neither subscribes nor requests OpenD data.
    pub fn apply_cached_quote(&mut self, view: &moo::SymbolView) -> bool {
        if !self.members.contains(&view.symbol) {
            return false;
        }
        let quote = EtfQuoteView {
            // R3M-004 — direct propagation; not used for ranking/ordering.
            rolling_3m_pct: view.rolling_3m_pct,
            last_price: view.quote.as_ref().and_then(|q| q.last_price.clone()),
            change_rate: view.quote.as_ref().and_then(|q| q.change_rate.clone()),
            change_rate_f64: view.quote.as_ref().and_then(|q| {
                q.change_rate
                    .as_deref()
                    .and_then(|value| value.trim_end_matches('%').parse::<f64>().ok())
                    .filter(|value| value.is_finite())
            }),
            name: view.display.name.clone(),
        };
        // R3M-004: a rolling-only change is a real change (drives redraw) but
        // never affects ranking/ordering.
        let rolling_changed = self
            .quotes
            .get(&view.symbol)
            .map(|old| old.rolling_3m_pct != quote.rolling_3m_pct)
            != Some(false);
        let changed = rolling_changed
            || self.quotes.get(&view.symbol).map(|old| {
                old.last_price != quote.last_price
                    || old.change_rate != quote.change_rate
                    || old.name != quote.name
            }) != Some(false);
        self.quotes.insert(view.symbol.clone(), quote);
        // Ranking is derived only from changed quote payloads. Re-sorting all
        // ETF rows for an unchanged duplicate push was a hidden full-view
        // rebuild on the hot IPC path.
        if changed {
            self.update_rank_movements();
        }
        changed
    }

    pub fn has_selectable_rows(&self) -> bool {
        !self.unified().is_empty()
    }

    pub fn selected_index_for_len(&self, len: usize) -> Option<usize> {
        if len == 0 {
            None
        } else {
            Some(self.selected_index.unwrap_or(0).min(len - 1))
        }
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.selected_index_for_len(self.unified().len())
    }

    pub fn move_selection(&mut self, delta: isize) -> bool {
        let len = self.unified().len();
        if len == 0 {
            let changed = self.selected_index.take().is_some();
            return changed;
        }
        let current = self.selected_index.unwrap_or(0).min(len - 1);
        let next = if delta.is_negative() {
            current.saturating_sub(delta.unsigned_abs())
        } else {
            current.saturating_add(delta as usize).min(len - 1)
        };
        if self.selected_index == Some(next) {
            false
        } else {
            self.selected_index = Some(next);
            true
        }
    }
}

#[cfg(test)]
#[path = "etf_market_tests.rs"]
mod tests;
