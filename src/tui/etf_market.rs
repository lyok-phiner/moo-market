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

use crate::Security;

/// What should happen when the user presses Enter on this ETF row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EtfNavigationTarget {
    /// Open the generic Stock Detail page for the ETF itself.
    StockDetail,
    /// Open the Sector Detail page (Top30 Gainers/Losers) for the represented industry.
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
    /// Parsed numeric change rate for sorting; `f64::NAN` if unavailable.
    pub change_rate_f64: f64,
    pub movement: crate::tui::period_rank::RankMovement,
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
    /// Presentation-only rank movement state for the current ETF ordering.
    pub movements: HashMap<Security, crate::tui::period_rank::RankMovement>,
    previous_ranks: HashMap<Security, u32>,
    /// Authoritative, identity-keyed presentation state. This is deliberately
    /// separate from the transient sorted row vector.
    rank_movement_states: HashMap<Security, RankMovementState>,
    pub last_rank_change_at: Instant,
    pub last_rank_direction: Option<RankDirection>,
    /// Net rank movement accumulated during the active direction window.
    pub accumulated_rank_movement: i32,
}

#[derive(Debug, Clone)]
pub struct EtfQuoteView {
    pub last_price: Option<String>,
    pub change_rate: Option<String>,
    pub change_rate_f64: Option<f64>,
    pub name: Option<String>,
}

impl Default for EtfMarketState {
    fn default() -> Self {
        Self {
            members: Vec::new(),
            quotes: HashMap::new(),
            loading: true,
            error: None,
            selected_index: None,
            movements: HashMap::new(),
            previous_ranks: HashMap::new(),
            rank_movement_states: HashMap::new(),
            last_rank_change_at: Instant::now(),
            last_rank_direction: None,
            accumulated_rank_movement: 0,
        }
    }
}

impl EtfMarketState {
    /// Compute the unified ranking list, sorted descending by change_percent.
    /// Positive, zero, and negative values share one list. Missing changes placed last.
    /// Cached set of approved ETF codes, built once.
    fn approved_codes() -> std::collections::HashSet<&'static str> {
        crate::etf_manifest::APPROVED_ETF_CODES
            .iter()
            .copied()
            .collect()
    }

    /// Determine the navigation target for a security.
    fn navigation_target(security: &Security) -> EtfNavigationTarget {
        let approved = Self::approved_codes();
        if approved.contains(security.code.as_str()) {
            let industry_name =
                crate::etf_manifest::etf_industry_name(&security.code).unwrap_or("(unknown)");
            EtfNavigationTarget::SectorDetail { industry_name }
        } else {
            EtfNavigationTarget::StockDetail
        }
    }

    pub fn unified(&self) -> Vec<EtfMarketRow> {
        self.unified_at(Instant::now())
    }

    fn unified_at(&self, now: Instant) -> Vec<EtfMarketRow> {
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
                    change_rate_f64: qv.change_rate_f64.unwrap_or(f64::NAN),
                    movement: self.active_row_movement(security, now),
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
        self.rank_movement_states.retain(|security, state| {
            member_set.contains(security)
                && now.duration_since(state.changed_at) < RANK_DIRECTION_DISPLAY_DURATION
        });
        self.previous_ranks
            .retain(|security, _| member_set.contains(security));
        let current = self
            .unified_at(now)
            .into_iter()
            .enumerate()
            .map(|(index, row)| (row.security, (index + 1) as u32))
            .collect::<HashMap<_, _>>();
        let previous = std::mem::take(&mut self.previous_ranks);
        let mut changed = Vec::new();
        let mut movements = HashMap::new();
        for (security, &rank) in &current {
            let row_movement = match previous.get(security) {
                None => crate::tui::period_rank::RankMovement::New { current: rank },
                Some(&old_rank) if old_rank != rank => {
                    let (direction, delta) = if old_rank > rank {
                        (RankDirection::Up, (old_rank - rank) as i32)
                    } else {
                        (RankDirection::Down, -((rank - old_rank) as i32))
                    };
                    let state = self.rank_movement_states.entry(security.clone()).or_insert(
                        RankMovementState {
                            direction,
                            accumulated_movement: 0,
                            changed_at: now,
                        },
                    );
                    if state.direction == direction
                        && now.duration_since(state.changed_at) < RANK_DIRECTION_DISPLAY_DURATION
                    {
                        state.accumulated_movement += delta;
                    } else {
                        state.direction = direction;
                        state.accumulated_movement = delta;
                    }
                    state.changed_at = now;
                    changed.push((direction, state.accumulated_movement));
                    Self::rank_movement_for_rank(direction, state.accumulated_movement, rank)
                }
                Some(_) => self.active_row_movement(security, now),
            };
            movements.insert(security.clone(), row_movement);
        }
        self.movements = movements;
        self.previous_ranks = current;
        if let Some((direction, amount)) = changed.first().copied() {
            self.last_rank_direction = Some(direction);
            self.accumulated_rank_movement = amount;
            self.last_rank_change_at = now;
        } else if self.last_rank_direction.is_some_and(|_| {
            now.duration_since(self.last_rank_change_at) >= RANK_DIRECTION_DISPLAY_DURATION
        }) {
            self.last_rank_direction = None;
            self.accumulated_rank_movement = 0;
        }
    }

    fn rank_movement_for_rank(
        direction: RankDirection,
        amount: i32,
        rank: u32,
    ) -> crate::tui::period_rank::RankMovement {
        match direction {
            RankDirection::Up => crate::tui::period_rank::RankMovement::Up {
                previous: rank.saturating_add(amount.max(0) as u32),
                current: rank,
            },
            RankDirection::Down => crate::tui::period_rank::RankMovement::Down {
                previous: rank.saturating_add(amount.unsigned_abs()),
                current: rank,
            },
        }
    }

    fn active_row_movement(
        &self,
        security: &Security,
        now: Instant,
    ) -> crate::tui::period_rank::RankMovement {
        let rank = self.previous_ranks.get(security).copied().unwrap_or(0);
        self.rank_movement_states
            .get(security)
            .filter(|state| now.duration_since(state.changed_at) < RANK_DIRECTION_DISPLAY_DURATION)
            .map(|state| {
                Self::rank_movement_for_rank(state.direction, state.accumulated_movement, rank)
            })
            .unwrap_or(crate::tui::period_rank::RankMovement::Unchanged { rank })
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

    pub fn active_rank_movement(&self, now: Instant) -> Option<(RankDirection, i32)> {
        (now.duration_since(self.last_rank_change_at) < RANK_DIRECTION_DISPLAY_DURATION)
            .then_some(self.last_rank_direction)
            .flatten()
            .map(|direction| (direction, self.accumulated_rank_movement))
    }

    pub fn active_rank_direction(&self, now: Instant) -> Option<RankDirection> {
        self.active_rank_movement(now)
            .map(|(direction, _)| direction)
    }

    /// Return the set of ETF member Security values for RS exclusion.
    pub fn member_set(&self) -> std::collections::HashSet<Security> {
        self.members.iter().cloned().collect()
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
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::{Market, Security};

    fn security(code: &str) -> Security {
        Security::new(Market::Us, code)
    }
    fn quote(value: f64) -> EtfQuoteView {
        EtfQuoteView {
            last_price: Some("1".into()),
            change_rate: Some(value.to_string()),
            change_rate_f64: Some(value),
            name: None,
        }
    }

    fn seeded() -> (EtfMarketState, Security, Security, Instant) {
        let a = security("AAA");
        let b = security("BBB");
        let mut state = EtfMarketState {
            members: vec![a.clone(), b.clone()],
            ..Default::default()
        };
        state.quotes.insert(a.clone(), quote(2.0));
        state.quotes.insert(b.clone(), quote(1.0));
        let start = Instant::now();
        state.update_rank_movements_at(start);
        (state, a, b, start)
    }

    #[test]
    fn unchanged_updates_retain_state_and_do_not_extend_timer() {
        let (mut state, a, b, start) = seeded();
        state.quotes.insert(a.clone(), quote(1.0));
        state.quotes.insert(b.clone(), quote(2.0));
        let moved = start + Duration::from_secs(1);
        state.update_rank_movements_at(moved);
        state.update_rank_movements_at(moved + Duration::from_millis(500));
        assert_eq!(
            state.active_rank_movement_for(&a, moved + Duration::from_secs(4)),
            Some((RankDirection::Down, -1))
        );
        assert_eq!(
            state.active_rank_movement_for(&a, moved + Duration::from_secs(5)),
            None
        );
    }

    #[test]
    fn replacement_restarts_lifetime_and_reorder_keeps_identity() {
        let (mut state, a, b, start) = seeded();
        state.quotes.insert(a.clone(), quote(1.0));
        state.quotes.insert(b.clone(), quote(2.0));
        let first = start + Duration::from_secs(1);
        state.update_rank_movements_at(first);
        state.quotes.insert(a.clone(), quote(3.0));
        state.quotes.insert(b.clone(), quote(0.0));
        let second = first + Duration::from_secs(4);
        state.update_rank_movements_at(second);
        assert_eq!(
            state.active_rank_movement_for(&a, first + Duration::from_secs(5)),
            Some((RankDirection::Up, 1))
        );
        assert_eq!(
            state.active_rank_movement_for(&a, second + Duration::from_secs(5)),
            None
        );
        state.members.reverse();
        state.update_rank_movements_at(second + Duration::from_millis(1));
        assert_eq!(
            state.active_rank_movement_for(&a, second + Duration::from_millis(1)),
            Some((RankDirection::Up, 1))
        );
    }

    #[test]
    fn membership_rebuild_preserves_state_and_removal_prunes_it() {
        let (mut state, a, b, start) = seeded();
        state.quotes.insert(a.clone(), quote(1.0));
        state.quotes.insert(b.clone(), quote(2.0));
        let moved = start + Duration::from_secs(1);
        state.update_rank_movements_at(moved);
        state.members = vec![b.clone(), a.clone()];
        state.update_rank_movements_at(moved + Duration::from_millis(1));
        assert_eq!(
            state.active_rank_movement_for(&a, moved + Duration::from_millis(1)),
            Some((RankDirection::Down, -1))
        );
        state.members = vec![b];
        state.update_rank_movements_at(moved + Duration::from_millis(2));
        assert_eq!(
            state.active_rank_movement_for(&a, moved + Duration::from_millis(2)),
            None
        );
    }
}
