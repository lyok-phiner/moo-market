#[derive(Debug, Clone, PartialEq)]
pub enum StockDetailLoadState {
    Loading,
    Loaded(Box<moo::api::GetSnapshotResult>),
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum StockDetailOrigin {
    Watchlist {
        group: Option<String>,
        security: moo::Security,
        index: usize,
        scroll_offset: usize,
    },
    EtfBenchmark {
        security: moo::Security,
        index: usize,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct StockDetailPageState {
    pub security: moo::Security,
    pub display_symbol: String,
    pub display_name: String,
    pub load_state: StockDetailLoadState,
    pub request_generation: u64,
    pub active_connection_generation: u64,
    pub origin: StockDetailOrigin,
}
