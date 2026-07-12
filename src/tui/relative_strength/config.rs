use crate::{Market, Security};

/// Immutable configuration for the relative-strength engine.
#[derive(Debug, Clone)]
pub struct RelativeStrengthConfig {
    pub benchmark: Security,
    pub step_pp: f64,
}

impl Default for RelativeStrengthConfig {
    fn default() -> Self {
        Self {
            benchmark: Security::new(Market::Us, "SPY"),
            step_pp: 0.20,
        }
    }
}
