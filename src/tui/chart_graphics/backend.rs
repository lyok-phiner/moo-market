//! Terminal graphics backend detection.
//!
//! Uses a two-layer policy:
//! 1. Environment hints (KITTY_WINDOW_ID, TERM, TERM_PROGRAM)
//! 2. ratatui-image backend initialization

use std::sync::atomic::{AtomicU8, Ordering};

/// Selected graphical backend for chart rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartGraphicsBackend {
    /// Kitty graphics protocol via ratatui-image.
    Kitty,
    /// Unicode/Braille character-cell fallback.
    UnicodeFallback,
}

impl ChartGraphicsBackend {
    pub fn is_graphical(self) -> bool {
        matches!(self, Self::Kitty)
    }
}

static BACKEND: AtomicU8 = AtomicU8::new(0); // 0=unset, 1=Kitty, 2=Unicode

/// Check if graphics rendering is force-disabled via MOO_GRAPHICS=0.
pub fn is_graphics_disabled() -> bool {
    std::env::var("MOO_GRAPHICS").as_deref() == Ok("0")
}

/// Check if safe-mode graphics is requested (Halfblocks only, no terminal queries).
pub fn is_safe_mode() -> bool {
    std::env::var("MOO_GRAPHICS_SAFE_MODE").as_deref() == Ok("1")
}

/// Detect the Kitty graphics protocol backend using environment hints.
/// Returns true if the environment suggests Kitty is available.
fn env_hints_kitty() -> bool {
    // Check KITTY_WINDOW_ID
    if std::env::var("KITTY_WINDOW_ID").is_ok() {
        return true;
    }
    // Check TERM
    if let Ok(term) = std::env::var("TERM") {
        if term.contains("kitty") {
            return true;
        }
    }
    // Check TERM_PROGRAM
    if let Ok(prog) = std::env::var("TERM_PROGRAM") {
        if prog.eq_ignore_ascii_case("kitty") {
            return true;
        }
    }
    false
}

/// Probe and select the chart graphics backend.
///
/// Returns the selected backend and logs the decision via tracing.
pub fn probe_backend() -> ChartGraphicsBackend {
    // Check if already probed
    match BACKEND.load(Ordering::Relaxed) {
        1 => return ChartGraphicsBackend::Kitty,
        2 => return ChartGraphicsBackend::UnicodeFallback,
        _ => {}
    }

    // Respect MOO_GRAPHICS=0 disable switch
    if is_graphics_disabled() {
        tracing::info!("GRAPHICS_TRACE backend=unicode_fallback reason=\"MOO_GRAPHICS=0\"");
        BACKEND.store(2, Ordering::Relaxed);
        return ChartGraphicsBackend::UnicodeFallback;
    }

    let selected = if env_hints_kitty() {
        // Try initializing ratatui-image Kitty backend
        // For now, trust the environment hint since we can't probe
        // the protocol without a full terminal context
        tracing::info!(
            kitty_window_id = ?std::env::var("KITTY_WINDOW_ID").ok(),
            term = ?std::env::var("TERM").ok(),
            term_program = ?std::env::var("TERM_PROGRAM").ok(),
            "GRAPHICS_TRACE backend=kitty probe=success"
        );
        ChartGraphicsBackend::Kitty
    } else {
        tracing::info!("GRAPHICS_TRACE backend=unicode_fallback probe=failure reason=\"no Kitty environment hints\"");
        ChartGraphicsBackend::UnicodeFallback
    };

    let val = match selected {
        ChartGraphicsBackend::Kitty => 1,
        ChartGraphicsBackend::UnicodeFallback => 2,
    };
    BACKEND.store(val, Ordering::Relaxed);

    selected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_kitty_env_falls_back() {
        // Save and clear Kitty env vars for this test
        let saved_kw = std::env::var("KITTY_WINDOW_ID").ok();
        let saved_term = std::env::var("TERM").ok();
        let saved_tp = std::env::var("TERM_PROGRAM").ok();
        std::env::remove_var("KITTY_WINDOW_ID");
        std::env::remove_var("TERM");
        std::env::remove_var("TERM_PROGRAM");
        BACKEND.store(0, Ordering::Relaxed);
        let backend = probe_backend();
        assert_eq!(backend, ChartGraphicsBackend::UnicodeFallback);
        // Restore
        if let Some(v) = saved_kw {
            std::env::set_var("KITTY_WINDOW_ID", v);
        }
        if let Some(v) = saved_term {
            std::env::set_var("TERM", v);
        }
        if let Some(v) = saved_tp {
            std::env::set_var("TERM_PROGRAM", v);
        }
    }

    #[test]
    fn kitty_hint_detected() {
        // KITTY_WINDOW_ID hint
        std::env::set_var("KITTY_WINDOW_ID", "1");
        assert!(env_hints_kitty());
        std::env::remove_var("KITTY_WINDOW_ID");

        // TERM hint
        std::env::set_var("TERM", "xterm-kitty");
        assert!(env_hints_kitty());
        std::env::remove_var("TERM");

        // TERM_PROGRAM hint
        std::env::set_var("TERM_PROGRAM", "kitty");
        assert!(env_hints_kitty());
        std::env::remove_var("TERM_PROGRAM");
    }

    #[test]
    fn backend_caching_works() {
        BACKEND.store(1, Ordering::Relaxed);
        assert_eq!(probe_backend(), ChartGraphicsBackend::Kitty);
        BACKEND.store(0, Ordering::Relaxed);
    }
}
