//! GUI chart rendering modules.
//!
//! These modules contain pure GUI rendering and math helpers for the candlestick
//! and timeline charts. They consume data from GUI stores only and do not fetch
//! market data, access OpenD, or interact with the daemon.

pub mod candle;
pub mod timeline;
