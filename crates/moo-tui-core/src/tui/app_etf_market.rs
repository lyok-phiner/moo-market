//! ETF benchmark presentation hydration from daemon cache.
//!
//! Membership is independent of the active CUSTOM watchlist. Cached reads do
//! not subscribe, call OpenD, or alter daemon/TUI lifecycle ownership.
//!
//! BUGFIX-B05 clean break: cached-quote hydration for ETF members moved to
//! the background startup worker (`StartupEvent::EtfCachedQuotes`); the
//! main-thread synchronous path was deleted.

use super::App;

impl App {
    // Background hydration applies ETF quotes via `EtfCachedQuotes`; no
    // synchronous IPC is performed on the main thread during startup.
}
