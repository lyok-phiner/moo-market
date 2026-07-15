#[derive(Debug, Clone, PartialEq)]
pub enum StockDetailLoadState {
    Loading,
    Loaded(Box<crate::api::GetSnapshotResult>),
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum StockDetailOrigin {
    Industry {
        industry_code: String,
        detail_focus: super::model_industry_detail::IndustryDetailFocus,
        selected_code: Option<String>,
        selected_index: Option<usize>,
        scroll_offset: usize,
    },
    Watchlist {
        group: Option<String>,
        security: crate::Security,
        index: usize,
        scroll_offset: usize,
    },
    PeriodRank {
        security: crate::Security,
        index: usize,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct StockDetailPageState {
    pub security: crate::Security,
    pub display_symbol: String,
    pub display_name: String,
    pub load_state: StockDetailLoadState,
    pub request_generation: u64,
    pub active_connection_generation: u64,
    pub origin: StockDetailOrigin,
}
