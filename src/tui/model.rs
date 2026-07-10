#[path = "model_build.rs"]
mod model_build;
#[path = "model_format.rs"]
mod model_format;
#[path = "model_types.rs"]
mod model_types;

pub use model_build::{build_loaded_model, build_status_summary, data_state_summary};
pub use model_types::{
    apply_filter, build_group_picker, CandleDetailRow, DataState, GroupPickerItem,
    GroupPickerState, LiveRowState, LoadedViewModel, MainPanelFocus, SelectedSymbolDetail,
    StatusSummary, TuiSecondaryFeedDetail, WatchlistContext, WatchlistFocus, WatchlistSelection,
    WatchlistTableRow,
};

#[cfg(test)]
#[path = "model_detail_tests.rs"]
mod model_detail_tests;
#[cfg(test)]
#[path = "model_picker_filter_tests.rs"]
mod model_picker_filter_tests;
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
