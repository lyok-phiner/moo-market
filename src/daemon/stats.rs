#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaemonStats {
    pub opend_subscribe_requests: u64,
    pub opend_unsubscribe_requests: u64,
    pub opend_get_basic_quote_requests: u64,
}
