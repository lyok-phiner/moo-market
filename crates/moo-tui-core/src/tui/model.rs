#[path = "model_build.rs"]
mod model_build;
#[path = "model_format.rs"]
mod model_format;
#[path = "model_picker.rs"]
mod model_picker;
#[path = "model_stock_detail.rs"]
mod model_stock_detail;
#[path = "model_types.rs"]
mod model_types;
#[path = "model_watchlist.rs"]
mod model_watchlist;

pub use model_build::{build_loaded_model, build_status_summary, data_state_summary};

// P225 — share the single signed-percent formatter (P208) so the live Watchlist
// row path (`app_live`) renders explicit `+` for positive Change% instead of a
// local unsigned duplicate.
pub(crate) use model_format::format_percent;

pub use model_picker::{
    build_benchmark_picker, build_group_picker, BenchmarkPickerItem, BenchmarkPickerState,
    ChartSymbolPickerState, GroupPickerItem, GroupPickerState,
};
pub use model_stock_detail::{StockDetailLoadState, StockDetailOrigin, StockDetailPageState};
pub use model_types::{
    max_detail_scroll_offset, DetailScroll, MainPanelFocus, TuiPage, VisibleWatchlistFocus,
    WatchlistContext, WatchlistFocus, WatchlistSelection,
};
pub use model_watchlist::{
    CandleDetailRow, DataState, LiveRowState, LoadedViewModel, SelectedSymbolDetail, StatusSummary,
    WatchlistTableRow,
};

#[cfg(test)]
#[path = "model_detail_tests.rs"]
mod model_detail_tests;
#[cfg(test)]
#[cfg(test)]
#[path = "model_row_tests.rs"]
mod model_row_tests;
#[cfg(test)]
#[path = "model_selection_tests.rs"]
mod model_selection_tests;
#[cfg(test)]
#[path = "model_state_tests.rs"]
mod model_state_tests;
#[cfg(test)]
#[path = "model_test_fixtures.rs"]
mod model_test_fixtures;
