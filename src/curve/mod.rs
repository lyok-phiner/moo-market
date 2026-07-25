//! RS Curve Visualization — Phase CV1.
//!
//! Curve data model and provider contract. No renderer or TUI code.

pub mod error;
pub mod model;
pub mod provider;
pub mod session_axis;

pub use error::CurveProviderError;
pub use model::{CurveMetadata, CurvePoint, CurvePointStatus, CurveSeries};
pub use provider::{CurveProvider, CurveProviderAdapter};
pub mod sampler;
pub mod viewport;
pub use session_axis::{session_index_for_minute, SessionDate, SessionMinute};
pub use viewport::{MappedPoint, NormalizedY, ScaleMode, Viewport, ViewportResult, ZeroLinePolicy};
