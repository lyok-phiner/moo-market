//! BUGFIX-B04 correlated startup instrumentation.
//!
//! Emits bounded structured events on the `tui_startup` target so every
//! startup attempt is fully correlated end-to-end:
//!
//! ```text
//! startup_begin
//! ipc_connected
//! event_capabilities_accepted
//! watchlist_ready
//! selection_committed
//! timeline_interest_requested
//! timeline_event_received
//! timeline_event_applied
//! timeline_event_rejected(reason)
//! chart_state_ready
//! chart_first_render
//! ```
//!
//! Every event carries `startup_id`, `session_generation`, and (where
//! applicable) `selected_symbol`, so daemon-side `TIMELINE_LIFECYCLE` /
//! `TIMELINE_DAEMON_*` traces can be joined on symbol + generation.  No
//! timers or polling are introduced; emission happens at existing code points.
//!
//! Instrumentation is opt-in (`MOO_TUI_STARTUP_TRACE=1` or the existing
//! `MOO_TIMELINE_REFRESH_TRACE=1`); production runs keep the hot path at
//! zero cost.

use std::sync::OnceLock;

use moo::Security;

static ENABLED: OnceLock<bool> = OnceLock::new();

fn enabled() -> bool {
    *ENABLED.get_or_init(|| {
        std::env::var_os("MOO_TUI_STARTUP_TRACE").is_some()
            || std::env::var_os("MOO_TIMELINE_REFRESH_TRACE").is_some()
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StartupId(u64);

static STARTUP_ID: OnceLock<StartupId> = OnceLock::new();

impl StartupId {
    fn fresh() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        Self((std::process::id() as u64).wrapping_mul(0x9E37_79B9) ^ (nanos as u64))
    }
}

/// Record the process startup id (once) and emit `startup_begin`.  Called
/// once per process at startup; not gated (negligible cost).
#[doc(hidden)]
pub fn startup_begin() {
    let id = *STARTUP_ID.get_or_init(StartupId::fresh);
    if !enabled() {
        return;
    }
    tracing::info!(
        target: "tui_startup",
        event = "startup_begin",
        startup_id = id.0,
        process_id = std::process::id(),
        "TUI_STARTUP"
    );
}

/// Emit a structured startup event with the correlation fields.
pub fn emit(
    event: &'static str,
    session_generation: Option<u64>,
    symbol: Option<&Security>,
    reason: Option<&str>,
) {
    if !enabled() {
        return;
    }
    let startup_id = STARTUP_ID.get().map(|id| id.0);
    tracing::info!(
        target: "tui_startup",
        event,
        startup_id,
        session_generation,
        selected_symbol = symbol.map(|s| moo::api::helpers::format_symbol(s).to_string()),
        reason,
        "TUI_STARTUP"
    );
}

static CHART_FIRST_RENDER_EMITTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static FIRST_USEFUL_RENDER_EMITTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// One-shot `first_useful_render`: the first draw of a loaded watchlist.
pub(crate) fn emit_first_useful_render() {
    if !enabled()
        || FIRST_USEFUL_RENDER_EMITTED.swap(true, std::sync::atomic::Ordering::Relaxed)
    {
        return;
    }
    emit("first_useful_render", None, None, None);
}

/// One-shot `chart_first_render`: emitted the first time a draw shows the
/// selected symbol's intraday chart with a ready snapshot.
pub(crate) fn emit_chart_first_render(store: &crate::tui::data::TuiStore) {
    use crate::tui::data::TimelineClientStatus;
    if !enabled()
        || CHART_FIRST_RENDER_EMITTED.load(std::sync::atomic::Ordering::Relaxed)
    {
        return;
    }
    let symbol = store
        .active_timeline_key()
        .map(|key| key.symbol.clone())
        .or_else(|| {
            store.timelines.iter().find_map(|(_, state)| {
                state.snapshot.as_ref().map(|snapshot| snapshot.symbol.clone())
            })
        });
    let ready = store
        .active_timeline_key()
        .and_then(|key| store.timeline_snapshot_by_key(key))
        .is_some_and(|snapshot| {
            !snapshot.points.is_empty()
                && snapshot.status == TimelineClientStatus::Ready
        });
    if ready {
        CHART_FIRST_RENDER_EMITTED.store(true, std::sync::atomic::Ordering::Relaxed);
        emit("chart_first_render", None, symbol.as_ref(), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_id_is_stable_within_process() {
        startup_begin();
        let first = STARTUP_ID.get().copied().unwrap();
        let second = STARTUP_ID.get().copied().unwrap();
        assert_eq!(first, second);
    }
}
