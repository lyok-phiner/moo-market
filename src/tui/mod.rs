pub mod app;
pub mod chart_graphics;
mod components;
pub mod core_symbols;
pub mod curve_widget;
pub mod data_integrity;
#[cfg(debug_assertions)]
pub mod debug_etf_rank_lifetime;
pub mod display_code;
mod etf_market;
mod formatter;
mod group_activation;

pub mod input;
pub mod ipc;
mod ipc_connection;
mod ipc_group_membership;
pub mod ipc_live;
mod ipc_reorder;
mod ipc_stock_detail;

pub mod live_diagnostics;
pub mod live_probe;
pub mod local_time;
pub mod manual_symbol;
pub mod market_breadth;
mod membership_refresh;
pub mod model;
pub mod preferences;
pub mod price_flash;
pub mod render;
pub mod render_selected_detail;
mod reorder_worker;
pub mod rs_watchlist;
pub mod rs_widget;
pub mod screen;
mod startup;
#[doc(hidden)]
pub mod startup_test_support {
    pub use super::startup::retry_delay;
}
pub mod status_arbitration;
pub mod theme;
pub mod us_industry_monitor;
pub mod watchlist_charts;
pub mod watchlist_membership;
mod watchlist_mutation;
