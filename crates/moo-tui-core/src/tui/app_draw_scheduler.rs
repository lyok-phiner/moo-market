//! Draw-scheduler state machine (GOV-004 extraction from app.rs).
//!
//! Coalesces draw requests from heterogeneous sources behind a bounded
//! reason set and hands the renderer one coalesced `DrawReasons` per frame.
//! Pure state machine: no timers, no I/O, no App coupling.

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct DrawReasons(u16);

impl DrawReasons {
    const INITIAL: u16 = 1 << 0;
    const INPUT: u16 = 1 << 1;
    const LIVE_DATA: u16 = 1 << 2;
    const STARTUP: u16 = 1 << 3;
    const MEMBERSHIP: u16 = 1 << 4;
    const GROUP: u16 = 1 << 5;
    const PERIODIC: u16 = 1 << 6;

    pub(super) fn initial() -> Self {
        Self(Self::INITIAL)
    }
    pub(super) fn input() -> Self {
        Self(Self::INPUT)
    }
    pub(super) fn live_data() -> Self {
        Self(Self::LIVE_DATA)
    }
    pub(super) fn startup() -> Self {
        Self(Self::STARTUP)
    }
    pub(super) fn membership() -> Self {
        Self(Self::MEMBERSHIP)
    }
    pub(super) fn group() -> Self {
        Self(Self::GROUP)
    }
    pub(super) fn periodic() -> Self {
        Self(Self::PERIODIC)
    }

    pub(super) fn contains(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
    pub(super) fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }
    #[allow(dead_code)]
    fn is_empty(self) -> bool {
        self.0 == 0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct DrawSchedulerState {
    dirty: bool,
    pending_reasons: DrawReasons,
}

impl DrawSchedulerState {
    pub(super) fn new() -> Self {
        Self {
            dirty: true,
            pending_reasons: DrawReasons::initial(),
        }
    }
    pub(super) fn request(&mut self, reasons: DrawReasons) {
        self.dirty = true;
        self.pending_reasons.insert(reasons);
    }
    pub(super) fn take(&mut self) -> Option<DrawReasons> {
        if !self.dirty {
            return None;
        }
        self.dirty = false;
        let reasons = self.pending_reasons;
        self.pending_reasons = DrawReasons::default();
        Some(reasons)
    }
    #[allow(dead_code)]
    pub(super) fn is_dirty(&self) -> bool {
        self.dirty
    }
}

/// Record a draw request at the scheduler boundary. Keeping this accounting
/// next to the coalescing decision makes trace counters describe actual
/// requests rather than inferred loop iterations.
pub(super) fn request_draw(
    scheduler: &mut DrawSchedulerState,
    reasons: DrawReasons,
    render_requests: &mut u64,
    dirty_state_transitions: &mut u64,
) {
    *render_requests = render_requests.saturating_add(1);
    if !scheduler.is_dirty() {
        *dirty_state_transitions = dirty_state_transitions.saturating_add(1);
    }
    scheduler.request(reasons);
}

#[cfg(test)]
mod draw_scheduler_tests {
    use super::{DrawReasons, DrawSchedulerState};

    #[test]
    fn initial_state_requests_one_draw() {
        let mut state = DrawSchedulerState::new();
        assert!(state.take().is_some());
        assert!(state.take().is_none());
    }

    #[test]
    fn idle_iteration_does_not_draw() {
        let mut state = DrawSchedulerState::new();
        let _ = state.take();
        assert!(state.take().is_none());
    }

    #[test]
    fn multiple_updates_coalesce_to_one_draw() {
        let mut state = DrawSchedulerState::new();
        let _ = state.take();
        state.request(DrawReasons::live_data());
        state.request(DrawReasons::input());
        let reasons = state.take().expect("coalesced draw");
        assert!(reasons.contains(DrawReasons::live_data()));
        assert!(reasons.contains(DrawReasons::input()));
        assert!(state.take().is_none());
    }

    #[test]
    fn resize_like_request_marks_dirty() {
        let mut state = DrawSchedulerState::new();
        let _ = state.take();
        state.request(DrawReasons::periodic());
        assert!(state.take().is_some());
    }
}
