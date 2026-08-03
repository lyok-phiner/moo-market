//! RS Curve Visualization — Phases CV1–CV4.
//!
//! Curve data model, provider contract, viewport, sampler, and Unicode renderer.

pub mod error;
pub mod model;
pub mod provider;
pub mod session_axis;

pub use error::CurveProviderError;
pub use model::{CurveMetadata, CurvePoint, CurvePointStatus, CurveSeries};
pub use provider::{CurveProvider, CurveProviderAdapter};
pub mod renderer;
pub mod sampler;
pub use renderer::{RenderRow, UnicodeBuffer, UnicodeRenderer};
pub use sampler::{Sampler, ScreenPoint, ScreenSeries};
pub mod viewport;
pub use session_axis::{session_index_for_minute, SessionDate, SessionMinute};
pub use viewport::{MappedPoint, NormalizedY, ScaleMode, Viewport, ViewportResult, ZeroLinePolicy};
