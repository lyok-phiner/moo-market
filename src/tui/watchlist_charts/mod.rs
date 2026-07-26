//! RS-TUI Phase 002 — Watchlist Chart Panel Layout
//!
//! Pure geometry contract. No data, no renderer, no IPC access.
//! All functions are deterministic — given the same Rect, they produce the same result.

pub mod layout;
pub use layout::*;
