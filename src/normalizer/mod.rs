//! RS1m Phase 4.3.2 — Callback Event Normalizer.
//!
//! Converts raw `CallbackEvent` values into `NormalizedMarketEvent` values.
//! Pure normalization only — no business logic, no SessionCache, no RS.

pub mod event_normalizer;
pub use event_normalizer::{
    EventNormalizer, NormalizedMarketEvent, NormalizedPayload, NormalizerError,
};
