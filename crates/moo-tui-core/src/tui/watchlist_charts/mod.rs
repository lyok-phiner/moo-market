//! Watchlist Chart Panel — Geometry + Presentation Model
//!
//! RS-TUI Phase 002 (layout): Pure geometry contract. No data, no renderer, no IPC access.
//! RS-TUI Phase 003 (model): Immutable presentation view-models. No charts, no store access.
//!
//! The `pub use model::*` re-export is veiled (uses `pub(crate)` in the submodule)
//! because the model types are Phase 003 deliverables awaiting Phase 004 consumption.
//! `dead_code` is allowed at module level until Phase 004 wires them into the render path.

#![allow(dead_code)]

pub(crate) mod candle_pixel_renderer;
pub(crate) mod candle_renderer;
pub mod layout;
pub mod model;
pub mod panel;
pub(crate) mod pixel_renderer;
pub mod renderer;
pub(crate) mod rs_render_cache;
pub mod series;
pub(crate) mod timeline_renderer;

pub use layout::*;

pub(crate) mod rs_panel_model;
