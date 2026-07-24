//! RS1m Phase 4.1 — OpenD Connection Layer.
//!
//! Lowest infrastructure layer responsible for establishing, maintaining and
//! terminating the connection to OpenD. Contains no business logic and knows
//! nothing about RS, benchmarks, SessionCache, Calculator, or TUI.

mod connection;
mod error;
mod manager;
mod state;

pub use error::ConnectionError;
pub use manager::ConnectionManager;
pub use state::ConnectionState;
