use std::collections::{HashMap, HashSet};

use crate::{IndustryPlateView, Security};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndustryDisplayState {
    Pending,
    Absent,
    Resolved {
        plate_code: String,
        plate_name: String,
    },
}

impl IndustryDisplayState {
    pub fn display(&self) -> &str {
        match self {
            Self::Pending => "…",
            Self::Absent => "-",
            Self::Resolved { plate_code, .. } => plate_code,
        }
    }

    pub fn plate_name(&self) -> Option<&str> {
        match self {
            Self::Resolved { plate_name, .. } => Some(plate_name),
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
pub struct Top30IndustryState {
    generation: u64,
    current_symbols: HashSet<Security>,
    values: HashMap<Security, IndustryDisplayState>,
}

impl Top30IndustryState {
    pub fn begin_generation(&mut self, symbols: &[Security]) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.current_symbols = symbols.iter().cloned().collect();
        self.values
            .retain(|symbol, _| self.current_symbols.contains(symbol));
        for symbol in symbols {
            self.values
                .entry(symbol.clone())
                .or_insert(IndustryDisplayState::Pending);
        }
        self.generation
    }

    pub fn apply(&mut self, generation: u64, industries: Vec<IndustryPlateView>) {
        if generation != self.generation {
            return;
        }
        for industry in industries {
            if !self.current_symbols.contains(&industry.security) {
                continue;
            }
            let state = if let Some(ref code) = industry.primary_plate_code {
                IndustryDisplayState::Resolved {
                    plate_code: code.clone(),
                    plate_name: industry.primary_plate_name.clone().unwrap_or_default(),
                }
            } else {
                IndustryDisplayState::Absent
            };
            self.values.insert(industry.security, state);
        }
        for symbol in &self.current_symbols {
            if matches!(self.values.get(symbol), Some(IndustryDisplayState::Pending)) {
                self.values
                    .insert(symbol.clone(), IndustryDisplayState::Absent);
            }
        }
    }

    pub fn mark_error(&mut self, generation: u64) {
        if generation != self.generation {
            return;
        }
        for symbol in &self.current_symbols {
            if matches!(self.values.get(symbol), Some(IndustryDisplayState::Pending)) {
                self.values
                    .insert(symbol.clone(), IndustryDisplayState::Absent);
            }
        }
    }

    pub fn get(&self, symbol: &Security) -> IndustryDisplayState {
        self.values
            .get(symbol)
            .cloned()
            .unwrap_or(IndustryDisplayState::Pending)
    }
}

pub fn truncate_industry(value: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if value.chars().count() <= width {
        return value.to_string();
    }
    if width == 1 {
        return "…".into();
    }
    let mut truncated: String = value.chars().take(width - 1).collect();
    truncated.push('…');
    truncated
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Market;

    #[test]
    fn generations_prevent_cross_assignment_and_remove_stale_symbols() {
        let a = Security::new(Market::Us, "A");
        let b = Security::new(Market::Us, "B");
        let mut state = Top30IndustryState::default();
        let old = state.begin_generation(std::slice::from_ref(&a));
        let current = state.begin_generation(std::slice::from_ref(&b));
        state.apply(
            old,
            vec![IndustryPlateView {
                security: a.clone(),
                primary_plate_code: Some("A1".into()),
                primary_plate_name: Some("Old".into()),
                all_industry_plates: vec![],
            }],
        );
        assert_eq!(state.get(&a), IndustryDisplayState::Pending);
        state.mark_error(current);
        assert_eq!(state.get(&b), IndustryDisplayState::Absent);
    }

    #[test]
    fn unicode_truncation_is_safe_and_preserves_raw_input() {
        let raw = "半导体与半导体设备";
        assert_eq!(truncate_industry(raw, 5), "半导体与…");
        assert_eq!(raw, "半导体与半导体设备");
        assert_eq!(truncate_industry(raw, 1), "…");
    }
}
