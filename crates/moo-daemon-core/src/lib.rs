//! moo-daemon-core (000S.14): the daemon/service runtime crate.
//!
//! Owns the daemon service state, MarketDataService, resident session cache
//! integration, Product registry/cache integration, OpenD-facing orchestration,
//! feed/interest management, daemon IPC handlers, lifecycle support, and daemon
//! diagnostics/statistics. It depends on the root `moo` crate for API/config/
//! client types and on the lower foundation/model crates. The root `moo` crate
//! does NOT depend on this crate; the `moo-daemon` binary lives here and
//! composes root config/security helpers with this crate.

pub mod daemon;
pub mod ipc;
pub mod subscription;
#[cfg(feature = "integration-test-support")]
pub mod test_support;
