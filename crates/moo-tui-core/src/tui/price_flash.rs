use std::{collections::HashMap, time::Instant};

use moo::Security;

pub const PRICE_FLASH_DURATION_MS: u64 = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriceFlashDirection {
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PriceFlash {
    direction: PriceFlashDirection,
    changed_at: Instant,
}

/// GOV-013 — keyed by canonical `Security` (was: display-code `String`).
/// Market identity is preserved by the key type; no display-string parsing.
#[derive(Debug, Default, Clone)]
pub struct PriceFlashState {
    flashes: HashMap<Security, PriceFlash>,
}

impl PriceFlashState {
    pub fn record_change(
        &mut self,
        security: &Security,
        previous: &str,
        current: &str,
        now: Instant,
    ) {
        let (Some(previous), Some(current)) = (parse_price(previous), parse_price(current)) else {
            self.flashes.remove(security);
            return;
        };
        let direction = if current > previous {
            Some(PriceFlashDirection::Up)
        } else if current < previous {
            Some(PriceFlashDirection::Down)
        } else {
            None
        };
        match direction {
            Some(direction) => {
                self.flashes.insert(
                    security.clone(),
                    PriceFlash {
                        direction,
                        changed_at: now,
                    },
                );
            }
            None => {
                self.flashes.remove(security);
            }
        }
    }

    pub fn direction_for(&self, security: &Security, now: Instant) -> Option<PriceFlashDirection> {
        let flash = self.flashes.get(security)?;
        if now.saturating_duration_since(flash.changed_at).as_millis()
            <= PRICE_FLASH_DURATION_MS as u128
        {
            Some(flash.direction)
        } else {
            None
        }
    }

    pub fn expire_at(&mut self, now: Instant) {
        self.flashes.retain(|_, flash| {
            now.saturating_duration_since(flash.changed_at).as_millis()
                <= PRICE_FLASH_DURATION_MS as u128
        });
    }

    /// GOV-013 — retain by canonical Security. Membership replacement passes
    /// the authoritative Security set so still-member flashes survive.
    pub fn retain_securities(&mut self, securities: impl IntoIterator<Item = Security>) {
        let securities: std::collections::HashSet<_> = securities.into_iter().collect();
        self.flashes.retain(|symbol, _| securities.contains(symbol));
    }

    pub fn clear(&mut self) {
        self.flashes.clear();
    }
}

fn parse_price(value: &str) -> Option<f64> {
    value.parse::<f64>().ok().filter(|value| value.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn uptick_downtick_and_unchanged_tracking() {
        let now = Instant::now();
        let mut state = PriceFlashState::default();
        let aapl = Security::new(moo::Market::Us, "AAPL");
        state.record_change(&aapl, "100.00", "101.00", now);
        assert_eq!(
            state.direction_for(&aapl, now),
            Some(PriceFlashDirection::Up)
        );
        state.record_change(&aapl, "101.00", "100.00", now);
        assert_eq!(
            state.direction_for(&aapl, now),
            Some(PriceFlashDirection::Down)
        );
        state.record_change(&aapl, "100.00", "100.00", now);
        assert_eq!(state.direction_for(&aapl, now), None);
    }

    #[test]
    fn non_finite_and_removal_clear_state() {
        let now = Instant::now();
        let mut state = PriceFlashState::default();
        let aapl = Security::new(moo::Market::Us, "AAPL");
        let msft = Security::new(moo::Market::Us, "MSFT");
        state.record_change(&aapl, "100", "101", now);
        state.record_change(&aapl, "101", "NaN", now);
        assert_eq!(state.direction_for(&aapl, now), None);
        state.record_change(&aapl, "100", "101", now);
        state.retain_securities([msft.clone()]);
        assert_eq!(state.direction_for(&aapl, now), None);
        let _ = msft;
    }

    #[test]
    fn flash_expires_after_duration() {
        let now = Instant::now();
        let mut state = PriceFlashState::default();
        let aapl = Security::new(moo::Market::Us, "AAPL");
        state.record_change(&aapl, "100.00", "101.00", now);
        assert_eq!(
            state.direction_for(&aapl, now),
            Some(PriceFlashDirection::Up)
        );
        assert_eq!(
            state.direction_for(
                &aapl,
                now + Duration::from_millis(PRICE_FLASH_DURATION_MS + 1)
            ),
            None
        );
    }

    #[test]
    fn gov011_distinct_markets_with_same_code_stay_isolated() {
        // GOV-012 §9 latent multi-market hazard: canonical Security keys make
        // same-code cross-market identities structurally distinct.
        let now = Instant::now();
        let us_aapl = Security::new(moo::Market::Us, "AAPL");
        // Simulated second market with the same code via the raw constructor
        // (Security fields are public; no production parsing path needed).
        let jp_aapl_like = Security {
            market: moo::Market::Hk,
            code: "AAPL".into(),
            security_type: Default::default(),
        };
        let mut state = PriceFlashState::default();
        state.record_change(&us_aapl, "100", "101", now);
        assert_eq!(state.direction_for(&jp_aapl_like, now), None);
        state.record_change(&jp_aapl_like, "200", "199", now);
        assert_eq!(
            state.direction_for(&jp_aapl_like, now),
            Some(PriceFlashDirection::Down)
        );
        assert_eq!(
            state.direction_for(&us_aapl, now),
            Some(PriceFlashDirection::Up)
        );
    }
}
