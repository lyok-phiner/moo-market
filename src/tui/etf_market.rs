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
                    movement: self
                        .movements
                        .get(security)
                        .copied()
                        .unwrap_or(crate::tui::period_rank::RankMovement::New { current: 0 }),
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
        if now.duration_since(self.last_rank_change_at) >= RANK_DIRECTION_DISPLAY_DURATION {
            self.last_rank_direction = None;
            self.accumulated_rank_movement = 0;
        }
        let current = self
            .unified()
            .into_iter()
            .enumerate()
            .map(|(index, row)| (row.security, (index + 1) as u32))
            .collect::<HashMap<_, _>>();
        self.movements = current
            .iter()
            .map(|(security, &rank)| {
                let movement = match self.previous_ranks.get(security) {
                    None => crate::tui::period_rank::RankMovement::New { current: rank },
                    Some(&previous) if previous > rank => {
                        crate::tui::period_rank::RankMovement::Up {
                            previous,
                            current: rank,
                        }
                    }
                    Some(&previous) if previous < rank => {
                        crate::tui::period_rank::RankMovement::Down {
                            previous,
                            current: rank,
                        }
                    }
                    Some(&rank) => crate::tui::period_rank::RankMovement::Unchanged { rank },
                };
                (security.clone(), movement)
            })
            .collect();
        let movement =
            self.members
                .iter()
                .find_map(|security| match self.movements.get(security) {
                    Some(crate::tui::period_rank::RankMovement::Up { previous, current }) => {
                        Some((RankDirection::Up, (*previous as i32) - (*current as i32)))
                    }
                    Some(crate::tui::period_rank::RankMovement::Down { previous, current }) => {
                        Some((
                            RankDirection::Down,
                            -((*current as i32) - (*previous as i32)),
                        ))
                    }
                    _ => None,
                });
        if let Some((direction, delta)) = movement {
            if self.last_rank_direction == Some(direction)
                && now.duration_since(self.last_rank_change_at) < RANK_DIRECTION_DISPLAY_DURATION
            {
                self.accumulated_rank_movement += delta;
            } else {
                self.accumulated_rank_movement = delta;
            }
            self.last_rank_change_at = now;
            self.last_rank_direction = Some(direction);
        }
        self.previous_ranks = current;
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
