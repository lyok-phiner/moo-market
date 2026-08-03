//! moo-tui-core (000S.13): the client-side TUI application crate.
//!
//! Owns TUI application state, presentation models, layout/render preparation,
//! client-side TUI runtime logic, and TUI-specific RS presentation. It depends
//! on the root `moo` crate for service/client APIs and on `moo_domain` for
//! domain data. The root `moo` crate does NOT depend on this crate; the
//! `moo-tui` binary lives here and composes root client APIs with this crate.

pub mod curve;
pub mod tui;
pub mod tui_curve;
pub mod tui_renderer;
pub mod tui_rs_data;
pub mod watchlist_runtime;
