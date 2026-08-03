//! RS1m Phase 6.2 — TUI Curve Layout.
//!
//! Converts CurveSnapshot into terminal layout primitives without rendering.

pub mod curve_layout;
pub use curve_layout::{CoordinateMapper, CurveLayout, MappedPoint, ViewportLayout};
