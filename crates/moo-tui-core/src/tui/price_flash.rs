use std::{collections::HashMap, time::Instant};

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

#[derive(Debug, Default, Clone)]
pub struct PriceFlashState {
    flashes: HashMap<String, PriceFlash>,
}

impl PriceFlashState {
    pub fn record_change(&mut self, symbol: &str, previous: &str, current: &str, now: Instant) {
        let (Some(previous), Some(current)) = (parse_price(previous), parse_price(current)) else {
            self.flashes.remove(symbol);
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
                    symbol.to_string(),
                    PriceFlash {
                        direction,
                        changed_at: now,
                    },
                );
            }
            None => {
                self.flashes.remove(symbol);
            }
        }
    }

    pub fn direction_for(&self, symbol: &str, now: Instant) -> Option<PriceFlashDirection> {
        let flash = self.flashes.get(symbol)?;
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

    pub fn retain_symbols(&mut self, symbols: impl IntoIterator<Item = String>) {
        let symbols = symbols
            .into_iter()
            .collect::<std::collections::HashSet<_>>();
        self.flashes.retain(|symbol, _| symbols.contains(symbol));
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
        state.record_change("US.AAPL", "100.00", "101.00", now);
        assert_eq!(
            state.direction_for("US.AAPL", now),
            Some(PriceFlashDirection::Up)
        );
        state.record_change("US.AAPL", "101.00", "100.00", now);
        assert_eq!(
            state.direction_for("US.AAPL", now),
            Some(PriceFlashDirection::Down)
        );
        state.record_change("US.AAPL", "100.00", "100.00", now);
        assert_eq!(state.direction_for("US.AAPL", now), None);
    }

    #[test]
    fn non_finite_and_removal_clear_state() {
        let now = Instant::now();
        let mut state = PriceFlashState::default();
        state.record_change("US.AAPL", "100", "101", now);
        state.record_change("US.AAPL", "101", "NaN", now);
        assert_eq!(state.direction_for("US.AAPL", now), None);
        state.record_change("US.AAPL", "100", "101", now);
        state.retain_symbols(["US.MSFT".to_string()]);
        assert_eq!(state.direction_for("US.AAPL", now), None);
    }

    #[test]
    fn flash_expires_after_duration() {
        let now = Instant::now();
        let mut state = PriceFlashState::default();
        state.record_change("US.AAPL", "100.00", "101.00", now);
        assert_eq!(
            state.direction_for("US.AAPL", now),
            Some(PriceFlashDirection::Up)
        );
        assert_eq!(
            state.direction_for(
                "US.AAPL",
                now + Duration::from_millis(PRICE_FLASH_DURATION_MS + 1)
            ),
            None
        );
    }
}
