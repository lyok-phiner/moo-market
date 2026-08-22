//! Shared, presentation-only TUI primitives.
//!
//! Compatible symbol/price/change list views must reuse these components before
//! adding panel-local styling. The layer consumes panel RenderModel inputs and
//! produces themed spans/cells; it does not own groups, membership, IPC,
//! subscriptions, daemon state, quote acquisition, or feature ownership.
//!
//! `crate::tui::theme` remains authoritative for semantic palette and theme
//! roles. A panel may bypass `list_row` only for a materially incompatible
//! contract such as chart geometry, a fixed multi-column strip, or an
//! incompatible complex table; compatible lower-level helpers must still be
//! reused.
#![allow(dead_code, unused_imports)]

pub(crate) mod list_row;
pub(crate) mod market_text;
pub(crate) mod price_flash;
pub(crate) mod rolling_3m;
pub(crate) mod selection;
pub(crate) mod spacing;
pub(crate) mod timeline;
