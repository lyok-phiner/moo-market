//! GRAPHICS-001 — Kitty Pixel Chart Architecture
//!
//! Graphical terminal chart renderer using `ratatui-image` for Kitty protocol
//! support and `image` for RGBA pixel buffers. Falls back to Unicode when
//! Kitty is unavailable.

pub mod backend;
pub mod palette;
pub mod rasterizer;
pub mod runtime;
#[cfg(test)]
mod runtime_tests;
pub mod state;

pub use backend::{probe_backend, ChartGraphicsBackend};
pub use runtime::GraphicsRuntime;
pub use state::GraphicsChartState;
