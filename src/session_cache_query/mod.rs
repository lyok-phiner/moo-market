//! RS1m Phase 4.4.2 — SessionCache Query Interface.
//!
//! Read-only query interface for SessionCache. No calculation, no mutation.

pub mod query;
pub use query::{DaySeriesView, SessionCacheReader, SessionSnapshot};
