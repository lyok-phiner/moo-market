//! P215 — two-symbol chart area binding state (left/right).
//!
//! Pure, terminal-independent state owned by `App`. The renderer is a consumer
//! of the two resolutions here; it never owns persistent binding state.

use std::collections::HashSet;

use moo::Security;

/// Which of the two chart slots (A = left, B = right).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartSlot {
    A,
    B,
}

impl ChartSlot {
    pub const ALL: [ChartSlot; 2] = [ChartSlot::A, ChartSlot::B];

    pub const fn index(self) -> usize {
        match self {
            ChartSlot::A => 0,
            ChartSlot::B => 1,
        }
    }

    pub const fn from_index(i: usize) -> Option<ChartSlot> {
        match i {
            0 => Some(ChartSlot::A),
            1 => Some(ChartSlot::B),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            ChartSlot::A => "A",
            ChartSlot::B => "B",
        }
    }
}

/// A single slot's bound symbol (may be `None`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChartSlotBinding {
    pub security: Option<Security>,
}

/// Explicit two-slot chart binding model.
///
/// A = left group, B = right group. Assignment writes only the active slot;
/// switching the active slot preserves both bindings.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartViewState {
    pub bindings: [ChartSlotBinding; 2],
    pub active: ChartSlot,
}

impl Default for ChartViewState {
    fn default() -> Self {
        Self {
            bindings: Default::default(),
            active: ChartSlot::A,
        }
    }
}

impl ChartViewState {
    pub fn is_empty(&self) -> bool {
        self.bindings.iter().all(|b| b.security.is_none())
    }

    pub fn active(&self) -> ChartSlot {
        self.active
    }

    pub fn is_active(&self, slot: ChartSlot) -> bool {
        self.active == slot
    }

    pub fn security(&self, slot: ChartSlot) -> Option<&Security> {
        self.bindings[slot.index()].security.as_ref()
    }

    fn set_security(&mut self, slot: ChartSlot, security: Option<Security>) {
        self.bindings[slot.index()].security = security;
    }

    /// P234 — assign a symbol to a specific slot (shared path for both A and B).
    pub fn set_security_for(&mut self, slot: ChartSlot, security: Security) {
        self.set_security(slot, Some(security));
    }

    /// P236 — collect all distinct bound securities from chart slots.
    /// Order: A first, then B, deduplicated.
    pub fn bound_securities(&self) -> Vec<Security> {
        let mut out = Vec::with_capacity(2);
        for slot in ChartSlot::ALL {
            if let Some(sec) = self.security(slot) {
                if !out.contains(sec) {
                    out.push(sec.clone());
                }
            }
        }
        out
    }

    /// Cycle the active slot A ↔ B; bindings are untouched.
    pub fn switch_active(&mut self) {
        self.active = match self.active {
            ChartSlot::A => ChartSlot::B,
            ChartSlot::B => ChartSlot::A,
        };
    }

    /// Assign a symbol to the active slot only.
    pub fn assign_active(&mut self, security: Security) {
        self.set_security(self.active, Some(security));
    }

    /// P215 initial binding policy, from authoritative Watchlist order.
    /// A = rows[selected] (fallback first); B = the next distinct authoritative
    /// symbol after the selected one (wrapping); `None` if none exists.
    pub fn init_from_rows(&mut self, rows: &[Security], selected: usize) {
        let mut seen: HashSet<Security> = HashSet::new();
        let primary = rows
            .get(selected)
            .cloned()
            .or_else(|| rows.first().cloned());
        if let Some(p) = primary.as_ref() {
            seen.insert(p.clone());
        }
        let secondary = rows
            .iter()
            .skip(selected + 1)
            .chain(rows.iter().take(selected))
            .find(|s| seen.insert((*s).clone()))
            .cloned();
        self.bindings[0].security = primary;
        self.bindings[1].security = secondary;
    }

    /// Reconcile bindings against new authoritative rows (Security-identity
    /// based). A bound symbol that still exists is preserved; a disappeared
    /// (or `None`) slot is resolved to a deterministic authoritative symbol or
    /// `None`. The other slot is never touched.
    pub fn reconcile(&mut self, rows: &[Security]) {
        for slot in ChartSlot::ALL {
            self.reconcile_slot(slot, rows);
        }
    }

    fn reconcile_slot(&mut self, slot: ChartSlot, rows: &[Security]) {
        if let Some(bound) = self.security(slot) {
            if rows.contains(bound) {
                return; // keep valid identity
            }
        }
        // Bound disappeared or was None: resolve deterministically to the first
        // authoritative symbol, or None if the Watchlist is empty.
        self.set_security(slot, rows.first().cloned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo::Market;

    fn sec(code: &str) -> Security {
        Security::new(Market::Us, code)
    }

    #[test]
    fn default_active_is_a_and_empty() {
        let s = ChartViewState::default();
        assert_eq!(s.active(), ChartSlot::A);
        assert!(s.is_empty());
    }

    #[test]
    fn slot_index_label_stable() {
        for (slot, idx, label) in [(ChartSlot::A, 0usize, "A"), (ChartSlot::B, 1, "B")] {
            assert_eq!(slot.index(), idx);
            assert_eq!(slot.as_str(), label);
            assert_eq!(ChartSlot::from_index(idx), Some(slot));
        }
        assert_eq!(ChartSlot::from_index(2), None);
    }

    #[test]
    fn init_a_selected_b_next_distinct() {
        let rows = vec![sec("AAPL"), sec("NVDA"), sec("TSLA")];
        let mut s = ChartViewState::default();
        s.init_from_rows(&rows, 0);
        assert_eq!(s.security(ChartSlot::A), Some(&sec("AAPL")));
        assert_eq!(s.security(ChartSlot::B), Some(&sec("NVDA")));
    }

    #[test]
    fn init_b_wraps_when_selected_at_end() {
        let rows = vec![sec("AAPL"), sec("NVDA")];
        let mut s = ChartViewState::default();
        s.init_from_rows(&rows, 1);
        assert_eq!(s.security(ChartSlot::A), Some(&sec("NVDA")));
        assert_eq!(s.security(ChartSlot::B), Some(&sec("AAPL")));
    }

    #[test]
    fn one_symbol_leaves_b_none() {
        let mut s = ChartViewState::default();
        s.init_from_rows(&[sec("AAPL")], 0);
        assert_eq!(s.security(ChartSlot::A), Some(&sec("AAPL")));
        assert_eq!(s.security(ChartSlot::B), None);
    }

    #[test]
    fn empty_rows_leave_both_none() {
        let mut s = ChartViewState::default();
        s.init_from_rows(&[], 0);
        assert!(s.is_empty());
    }

    #[test]
    fn active_cycle_ab() {
        let mut s = ChartViewState::default();
        assert_eq!(s.active(), ChartSlot::A);
        s.switch_active();
        assert_eq!(s.active(), ChartSlot::B);
        s.switch_active();
        assert_eq!(s.active(), ChartSlot::A);
    }

    #[test]
    fn assign_changes_only_active_slot() {
        let mut s = ChartViewState::default();
        s.init_from_rows(&[sec("AAPL"), sec("NVDA")], 0);
        s.assign_active(sec("TSLA")); // active A
        assert_eq!(s.security(ChartSlot::A), Some(&sec("TSLA")));
        assert_eq!(s.security(ChartSlot::B), Some(&sec("NVDA")));
        s.switch_active(); // B
        s.assign_active(sec("MSFT"));
        assert_eq!(s.security(ChartSlot::A), Some(&sec("TSLA")));
        assert_eq!(s.security(ChartSlot::B), Some(&sec("MSFT")));
    }

    #[test]
    fn same_symbol_can_occupy_both_slots() {
        let mut s = ChartViewState::default();
        s.init_from_rows(&[sec("AAPL"), sec("NVDA")], 0);
        s.assign_active(sec("AAPL"));
        s.switch_active();
        s.assign_active(sec("AAPL"));
        assert_eq!(s.security(ChartSlot::A), Some(&sec("AAPL")));
        assert_eq!(s.security(ChartSlot::B), Some(&sec("AAPL")));
    }

    #[test]
    fn reconcile_preserves_valid_identity_and_repairs_missing() {
        let mut s = ChartViewState::default();
        s.init_from_rows(&[sec("AAPL"), sec("NVDA")], 0);
        s.reconcile(&[sec("ORCL"), sec("AAPL")]);
        // A (AAPL) preserved; B (NVDA) repaired to the first authoritative symbol.
        assert_eq!(s.security(ChartSlot::A), Some(&sec("AAPL")));
        assert_eq!(s.security(ChartSlot::B), Some(&sec("ORCL")));
    }
}
