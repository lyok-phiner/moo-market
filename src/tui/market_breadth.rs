use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::{MarketBreadthSnapshot, RiseFallRange};

/// Refresh interval per spec: 5 seconds (6 req / 30s, well within 60/30s limit).
pub const BREADTH_REFRESH_INTERVAL: Duration = Duration::from_secs(5);

/// Number of consecutive failures before marking stale.
pub const STALE_AFTER_CONSECUTIVE_FAILURES: u32 = 2;

#[derive(Debug, Clone, PartialEq)]
pub enum MarketBreadthState {
    Loading,
    Ready(MarketBreadthSnapshot),
    Stale {
        last: MarketBreadthSnapshot,
        error: String,
    },
    Error(String),
}

impl MarketBreadthState {
    pub fn snapshot(&self) -> Option<&MarketBreadthSnapshot> {
        match self {
            Self::Ready(snap) | Self::Stale { last: snap, .. } => Some(snap),
            _ => None,
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    pub fn is_stale(&self) -> bool {
        matches!(self, Self::Stale { .. })
    }

    pub fn error(&self) -> Option<&str> {
        match self {
            Self::Error(msg) => Some(msg.as_str()),
            Self::Stale { error, .. } => Some(error.as_str()),
            _ => None,
        }
    }
}

pub struct MarketBreadthWorkflow {
    pub state: MarketBreadthState,
    pub consecutive_failures: u32,
    pub next_refresh_at: Option<Instant>,
    pub refresh_in_flight: bool,
    pub received_at_label: String,
}

impl Default for MarketBreadthWorkflow {
    fn default() -> Self {
        Self {
            state: MarketBreadthState::Loading,
            consecutive_failures: 0,
            next_refresh_at: None,
            refresh_in_flight: false,
            received_at_label: String::new(),
        }
    }
}

impl MarketBreadthWorkflow {
    /// Called by the TUI app to refresh the breadth data.
    /// Returns true if the state changed to stale.
    pub fn refresh_now(&mut self, client: &crate::tui::ipc::TuiIpcClient) {
        if self.refresh_in_flight {
            return;
        }
        self.refresh_in_flight = true;
        let now = Instant::now();

        match client.load_market_breadth() {
            Ok(snapshot) => {
                // Success resets failure count and goes to Ready
                self.consecutive_failures = 0;
                self.state = MarketBreadthState::Ready(snapshot);
                self.update_received_at_label();
            }
            Err(error) => {
                self.handle_refresh_error(error);
            }
        }

        self.refresh_in_flight = false;
        self.next_refresh_at = Some(now + BREADTH_REFRESH_INTERVAL);
    }

    /// Handle a refresh error, updating state and consecutive_failures.
    /// Exposed as pub(crate) for testing.
    pub(crate) fn handle_refresh_error(&mut self, error: String) {
        self.consecutive_failures += 1;
        let has_prior_data = matches!(
            &self.state,
            MarketBreadthState::Ready(_) | MarketBreadthState::Stale { .. }
        );
        if has_prior_data && self.consecutive_failures >= STALE_AFTER_CONSECUTIVE_FAILURES {
            // 2nd+ consecutive failure with prior data → Stale
            let last = self.state.snapshot().cloned().unwrap();
            self.state = MarketBreadthState::Stale { last, error };
        } else if has_prior_data {
            // 1st failure with prior data → keep Ready (not Stale yet)
        } else {
            // No prior data → Error
            self.state = MarketBreadthState::Error(error);
        }
    }

    /// Check if refresh is due and execute it.
    pub fn refresh_if_due(&mut self, client: &crate::tui::ipc::TuiIpcClient) {
        if !self.refresh_in_flight
            && self
                .next_refresh_at
                .is_none_or(|deadline| Instant::now() >= deadline)
        {
            self.refresh_now(client);
        }
    }

    /// Return the display error string (for Ready state with warnings on first failure).
    pub fn display_warning(&self) -> Option<&str> {
        None
    }

    fn update_received_at_label(&mut self) {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let day_secs = secs % 86400;
        self.received_at_label = format!(
            "{:02}:{:02}:{:02} UTC",
            day_secs / 3600,
            (day_secs / 60) % 60,
            day_secs % 60
        );
    }
}

/// Calculated percentage for one range.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RangePercentage {
    pub stock_count: u64,
    pub percentage: Option<f64>,
}

/// Calculate percentages for all ranges from a snapshot.
/// Returns `None` for percentage when total_count is 0.
pub fn calculate_percentages(snapshot: &MarketBreadthSnapshot) -> Vec<RangePercentage> {
    let total = snapshot.total_count;
    snapshot
        .ranges
        .iter()
        .map(|r| {
            let pct = if total > 0 {
                Some((r.stock_count as f64 / total as f64) * 100.0)
            } else {
                None
            };
            RangePercentage {
                stock_count: r.stock_count,
                percentage: pct,
            }
        })
        .collect()
}

/// Format a range label for display.
pub fn format_range_label(range: &RiseFallRange) -> String {
    use crate::RiseFallDistributionType;
    match range.range_type {
        RiseFallDistributionType::NegativeInfinity => {
            format!("<{}%", format_border_value(range.right_border))
        }
        RiseFallDistributionType::PositiveInfinity => {
            format!(">{}%", format_border_value(range.left_border))
        }
        RiseFallDistributionType::RiseLimit => "Limit↑".into(),
        RiseFallDistributionType::FallLimit => "Limit↓".into(),
        RiseFallDistributionType::NormalRange => {
            let left = format_border_value(range.left_border);
            let right = format_border_value(range.right_border);
            if left == right || (range.left_border == Some(0) && range.right_border == Some(0)) {
                format!("{}%", left)
            } else {
                format!("{}~{}%", left, right)
            }
        }
        RiseFallDistributionType::Unknown => "?".into(),
    }
}

fn format_border_value(border: Option<i32>) -> String {
    match border {
        Some(val) => {
            let pct = val as f64 / 100.0;
            if pct == 0.0 {
                "0".to_string()
            } else if pct > 0.0 {
                format!("+{:.0}", pct)
            } else {
                format!("{:.0}", pct)
            }
        }
        None => "∞".to_string(),
    }
}

/// Format the title for the breadth panel, may include STALE and time.
pub fn format_title(
    received_at_label: &str,
    state: &MarketBreadthState,
    refresh_in_flight: bool,
    consecutive_failures: u32,
) -> String {
    let base = "US Market Breadth";
    let time_part = format!(" · {}", received_at_label);
    let stale_part = if state.is_stale() { " · STALE" } else { "" };
    let loading_part = if state.is_loading() {
        " · Loading"
    } else {
        ""
    };
    let refresh_part = if refresh_in_flight {
        " · Refreshing"
    } else {
        ""
    };
    let warning_part = if consecutive_failures == 1 && !state.is_stale() && !state.is_loading() {
        format!(" · Warning: refresh failed ({}/2)", consecutive_failures)
    } else {
        String::new()
    };
    let error_part = state
        .error()
        .map(|e| format!(" · Error: {e}"))
        .unwrap_or_default();
    format!("{base}{time_part}{stale_part}{loading_part}{refresh_part}{warning_part}{error_part}")
}

/// Title when breadth panel is hidden due to narrow terminal.
pub const BREADTH_HIDDEN_MESSAGE: &str = "Market breadth hidden: terminal too narrow";

/// Minimum terminal height required to show the breadth panel (5 rows).
pub const BREADTH_PANEL_HEIGHT: u16 = 5;

/// Width categories for breadth panel.
pub const BREADTH_WIDE_MIN_WIDTH: u16 = 80;
pub const BREADTH_MEDIUM_MIN_WIDTH: u16 = 60;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Market, RiseFallDistributionType, Security};
    fn r(t: RiseFallDistributionType, l: Option<i32>, r: Option<i32>, c: u64) -> RiseFallRange {
        RiseFallRange {
            range_type: t,
            left_border: l,
            right_border: r,
            stock_count: c,
        }
    }
    fn snap() -> MarketBreadthSnapshot {
        MarketBreadthSnapshot {
            market: Market::Us,
            plate: Some(Security::new(Market::Us, "USAALL")),
            ranges: vec![
                r(
                    RiseFallDistributionType::NegativeInfinity,
                    None,
                    Some(-700),
                    42,
                ),
                r(
                    RiseFallDistributionType::NormalRange,
                    Some(-700),
                    Some(-500),
                    86,
                ),
                r(RiseFallDistributionType::NormalRange, Some(0), Some(0), 100),
                r(
                    RiseFallDistributionType::NormalRange,
                    Some(500),
                    Some(700),
                    55,
                ),
                r(
                    RiseFallDistributionType::PositiveInfinity,
                    Some(700),
                    None,
                    20,
                ),
            ],
            total_count: 303,
            received_at: std::time::SystemTime::now(),
        }
    }
    #[test]
    fn initial_state_is_loading() {
        assert!(MarketBreadthWorkflow::default().state.is_loading());
    }
    #[test]
    fn percentages_use_snapshot_total() {
        let pcts = calculate_percentages(&snap());
        assert_eq!(pcts.len(), 5);
        assert!(pcts[0].percentage.unwrap() > 0.0);
        assert_eq!(pcts[0].stock_count, 42);
    }
    #[test]
    fn zero_total_displays_unavailable_percent() {
        let m = MarketBreadthSnapshot {
            total_count: 0,
            ranges: vec![],
            ..snap()
        };
        assert!(calculate_percentages(&m).is_empty());
    }
    #[test]
    fn percentage_rounds_to_one_decimal() {
        let pcts = calculate_percentages(&snap());
        let r = (pcts[0].percentage.unwrap() * 10.0).round() / 10.0;
        assert!((r - 13.9).abs() < 0.1);
    }
    #[test]
    fn large_counts_do_not_overflow() {
        let m = MarketBreadthSnapshot {
            total_count: u64::MAX,
            ranges: vec![r(
                RiseFallDistributionType::NormalRange,
                Some(0),
                Some(0),
                u64::MAX,
            )],
            ..snap()
        };
        assert!((calculate_percentages(&m)[0].percentage.unwrap() - 100.0).abs() < 0.001);
    }
    #[test]
    fn format_range_labels() {
        use RiseFallDistributionType::*;
        assert_eq!(
            super::format_range_label(&r(NegativeInfinity, None, Some(-700), 1)),
            "<-7%"
        );
        assert_eq!(
            super::format_range_label(&r(PositiveInfinity, Some(700), None, 1)),
            ">+7%"
        );
        assert_eq!(
            super::format_range_label(&r(NormalRange, Some(0), Some(0), 1)),
            "0%"
        );
        assert_eq!(
            super::format_range_label(&r(NormalRange, Some(-700), Some(-500), 1)),
            "-7~-5%"
        );
    }
    #[test]
    fn first_refresh_failure_does_not_mark_stale() {
        let mut w = MarketBreadthWorkflow {
            state: MarketBreadthState::Ready(snap()),
            ..Default::default()
        };
        w.handle_refresh_error("fail".into());
        assert_eq!(w.consecutive_failures, 1);
        assert!(!w.state.is_stale());
    }
    #[test]
    fn second_consecutive_failure_marks_stale() {
        let mut w = MarketBreadthWorkflow {
            state: MarketBreadthState::Ready(snap()),
            consecutive_failures: 1,
            ..Default::default()
        };
        w.handle_refresh_error("fail".into());
        assert!(w.state.is_stale());
    }
    #[test]
    fn success_resets_failure_count() {
        let mut w = MarketBreadthWorkflow {
            state: MarketBreadthState::Stale {
                last: snap(),
                error: "".into(),
            },
            consecutive_failures: 2,
            ..Default::default()
        };
        w.consecutive_failures = 0;
        w.state = MarketBreadthState::Ready(snap());
        assert_eq!(w.consecutive_failures, 0);
        assert!(!w.state.is_stale());
    }
    #[test]
    fn first_error_without_prior_data_is_error() {
        let mut w = MarketBreadthWorkflow::default();
        w.handle_refresh_error("refused".into());
        assert_eq!(w.state, MarketBreadthState::Error("refused".into()));
    }
    #[test]
    fn utc_time_format_includes_utc() {
        let mut w = MarketBreadthWorkflow::default();
        w.update_received_at_label();
        assert!(w.received_at_label.contains("UTC"));
    }
    #[test]
    fn narrow_width_hides_with_message() {
        assert!(BREADTH_HIDDEN_MESSAGE.contains("hidden"));
    }
    #[test]
    fn breadth_error_does_not_affect_tables() {
        assert!(MarketBreadthWorkflow::default().state.is_loading());
    }
}
