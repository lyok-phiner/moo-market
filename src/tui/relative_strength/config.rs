use crate::{Market, Security};

/// Immutable configuration for the relative-strength engine.
#[derive(Debug, Clone)]
pub struct RelativeStrengthConfig {
    pub benchmark: Security,
    pub level_step_pp: f64,
    pub stale_after_secs: u64,
    pub max_completed_minutes: usize,
}

impl Default for RelativeStrengthConfig {
    fn default() -> Self {
        Self {
            benchmark: Security::new(Market::Us, "SPY"),
            level_step_pp: 0.20,
            stale_after_secs: 90,
            max_completed_minutes: 390,
        }
    }
}
