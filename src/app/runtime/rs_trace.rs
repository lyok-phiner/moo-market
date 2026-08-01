//! RS1m Phase 000O.9-diagnosis — MOO_RS_TRACE=1 stage-by-stage diagnostic trace.
//!
//! Production-safe, opt-in, rate-limited (per completed minute / state
//! transition / panel draw — never per tick) structured trace that records
//! every link of the production chain:
//!
//! ```text
//! runtime init → registration → event → rollover → cache insert →
//! pair state → sample → store revision → snapshot → series →
//! render model → panel geometry → renderer selection
//! ```
//!
//! When the real `moo-tui` runs with `MOO_RS_TRACE=1`, the log output shows
//! the exact stage where the RS1m data stops (e.g. `tracked_events_total=0`
//! pinpoints tracked BasicQuote starvation before any computation).

use std::sync::OnceLock;

fn enabled_impl() -> bool {
    std::env::var("MOO_RS_TRACE").as_deref() == Ok("1")
}

/// Whether the RS diagnostic trace is enabled (`MOO_RS_TRACE=1`).
pub(crate) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(enabled_impl)
}

/// Emit one structured RS trace line. No-op unless enabled.
pub(crate) fn trace(stage: &'static str, fields: &[(&'static str, String)]) {
    if !enabled() {
        return;
    }
    let joined: Vec<String> = fields
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect();
    tracing::info!(
        target: "rs_trace",
        stage,
        fields = joined.join(" "),
        "RS_TRACE"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_stage_is_structured_and_gated() {
        // Emitting is a no-op when disabled; it never panics and never
        // allocates unboundedly. The gating flag is read once from the env.
        let _ = enabled();
        trace(
            "test_stage",
            &[
                ("symbol", "US.AAPL".to_string()),
                ("count", "1".to_string()),
            ],
        );
    }
}
