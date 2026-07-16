#[path = "model_build.rs"]
mod model_build;
#[path = "model_format.rs"]
mod model_format;
#[path = "model_industry_detail.rs"]
mod model_industry_detail;
#[path = "model_stock_detail.rs"]
mod model_stock_detail;
#[path = "model_types.rs"]
mod model_types;

pub use model_build::{build_loaded_model, build_status_summary, data_state_summary};
pub use model_industry_detail::{
    IndustryDetailFocus, IndustryDetailLoadState, IndustryDetailPageState,
    IndustryDetailRefreshReason,
};
pub use model_stock_detail::{StockDetailLoadState, StockDetailOrigin, StockDetailPageState};
pub use model_types::{
    build_group_picker, max_detail_scroll_offset, CandleDetailRow, DataState, DetailScroll,
    GroupPickerItem, GroupPickerState, LiveRowState, LoadedViewModel, MainPanelFocus,
    SelectedSymbolDetail, StatusSummary, TuiPage, TuiSecondaryFeedDetail, VisibleWatchlistFocus,
    WatchlistContext, WatchlistFocus, WatchlistSelection, WatchlistTableRow,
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
