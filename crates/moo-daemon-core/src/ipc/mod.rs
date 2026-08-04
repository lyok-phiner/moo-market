//! Daemon-side IPC: server, session, and request handlers.
//!
//! The wire codec, frame, and protocol message types live in the root `moo`
//! crate (`moo::ipc`); this module owns the daemon IPC server, sessions, and
//! the request dispatch that operates on the daemon service.

mod handlers;
mod handlers_custom_groups;
mod handlers_feed_views;
mod handlers_market_breadth;
mod handlers_market_data_views;
mod handlers_product_pilot;
mod handlers_resident_manifest;
mod handlers_response;
mod handlers_status;
mod handlers_subscriptions;
mod handlers_timeline;
mod handlers_us_industry;
mod handlers_warm_bootstrap;
mod handlers_watchlist;
mod handlers_watchlist_dispatch;
mod interest_helpers;
pub mod product_compat;
mod server;
mod session;

pub use handlers::handle_request;
pub use product_compat::{
    build_compatibility_bootstrap, compatibility_metrics, negotiate_capability, record_negotiation,
    record_resync, reset_compatibility_metrics_for_test, CompatibilityBootstrap,
    ProductCompatibilityMetrics,
};
pub use server::{IpcServer, IpcServerConfig};
pub use session::serve_connection;
