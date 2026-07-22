//! Data-only daemon lifecycle and operational status models.

use std::time::SystemTime;

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaemonStats {
    pub opend_subscribe_requests: u64,
    pub opend_unsubscribe_requests: u64,
    pub opend_get_basic_quote_requests: u64,
}

macro_rules! policy_stats {
    ($name:ident { $($field:ident : $ty:ty),+ $(,)? }) => {
        #[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        pub struct $name { $(pub $field: $ty),+ }
    };
}

policy_stats!(BasicQuotePolicyStats {
    active_lease_count: usize,
    active_symbol_count: usize,
    opend_subscribed_count: usize,
    pending_unsubscribe_count: usize,
    subscribe_failed_count: usize,
    unsubscribe_failed_count: usize
});
impl BasicQuotePolicyStats {
    pub fn new(
        active_lease_count: usize,
        active_symbol_count: usize,
        backend_subscribed_count: usize,
        pending_unsubscribe_count: usize,
        subscribe_failed_count: usize,
        unsubscribe_failed_count: usize,
    ) -> Self {
        Self {
            active_lease_count,
            active_symbol_count,
            opend_subscribed_count: backend_subscribed_count,
            pending_unsubscribe_count,
            subscribe_failed_count,
            unsubscribe_failed_count,
        }
    }
    pub fn backend_subscribed_count(&self) -> usize {
        self.opend_subscribed_count
    }
}
policy_stats!(OrderBookPolicyStats {
    active_lease_count: usize,
    active_symbol_count: usize,
    backend_subscribed_count: usize,
    pending_unsubscribe_count: usize,
    subscribe_failed_count: usize,
    unsubscribe_failed_count: usize
});
policy_stats!(TickerPolicyStats {
    active_lease_count: usize,
    active_symbol_count: usize,
    backend_subscribed_count: usize,
    pending_unsubscribe_count: usize,
    subscribe_failed_count: usize,
    unsubscribe_failed_count: usize
});
policy_stats!(TimelinePolicyStats {
    active_lease_count: usize,
    active_symbol_count: usize,
    backend_subscribed_count: usize,
    pending_unsubscribe_count: usize,
    subscribe_failed_count: usize,
    unsubscribe_failed_count: usize
});
policy_stats!(KlinePolicyStats {
    active_lease_count: usize,
    active_symbol_count: usize,
    active_symbol_period_count: usize,
    backend_subscribed_count: usize,
    pending_unsubscribe_count: usize,
    subscribe_failed_count: usize,
    unsubscribe_failed_count: usize
});

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum OpenDConnectionState {
    #[default]
    Disconnected,
    Connecting {
        attempt: u32,
    },
    Backoff {
        attempt: u32,
        retry_at: SystemTime,
        last_error: String,
    },
    Ready {
        server_version: Option<String>,
        protocol_version: Option<i32>,
        connected_at: SystemTime,
    },
    ShuttingDown,
}
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct OpenDConnectionStatus {
    pub state: OpenDConnectionState,
    pub generation: u64,
}
