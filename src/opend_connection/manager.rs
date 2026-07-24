use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::opend_connection::connection::SafeOpenDConnection;
use crate::opend_connection::error::ConnectionError;
use crate::opend_connection::state::ConnectionState;
use crate::MooConfig;

const RECONNECT_BASE_DELAY_MS: u64 = 1000;
const RECONNECT_MAX_DELAY_MS: u64 = 30_000;

pub struct ConnectionManager {
    config: MooConfig,
    conn: SafeOpenDConnection,
    reconnect_in_progress: Arc<AtomicBool>,
}

impl ConnectionManager {
    pub fn new(config: MooConfig) -> Self {
        Self {
            config,
            conn: SafeOpenDConnection::new(),
            reconnect_in_progress: Arc::new(AtomicBool::new(false)),
        }
    }

    pub async fn initialize(&self) -> Result<(), ConnectionError> {
        // Reserved for future startup validation; current impl in connect().
        Ok(())
    }

    pub async fn connect(&self) -> Result<(), ConnectionError> {
        let state = self.conn.state().await;
        if !state.can_connect() && state != ConnectionState::Disconnected {
            return Err(ConnectionError::AlreadyConnected { state });
        }
        self.conn.open(&self.config).await
    }

    pub async fn disconnect(&self) -> Result<(), ConnectionError> {
        self.conn.close().await
    }

    pub async fn reconnect(&self) -> Result<(), ConnectionError> {
        if self.reconnect_in_progress.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        let _ = self.conn.close().await;
        let mut delay = RECONNECT_BASE_DELAY_MS;
        loop {
            tokio::time::sleep(Duration::from_millis(delay)).await;
            match self.conn.open(&self.config).await {
                Ok(()) => {
                    self.reconnect_in_progress.store(false, Ordering::SeqCst);
                    return Ok(());
                }
                Err(e) => {
                    delay = (delay * 2).min(RECONNECT_MAX_DELAY_MS);
                    if delay >= RECONNECT_MAX_DELAY_MS {
                        self.reconnect_in_progress.store(false, Ordering::SeqCst);
                        return Err(ConnectionError::ReconnectFailed {
                            message: format!("exhausted retries, last error: {e}"),
                        });
                    }
                }
            }
        }
    }

    pub async fn is_connected(&self) -> bool {
        self.conn.state().await == ConnectionState::Connected
    }

    pub async fn state(&self) -> ConnectionState {
        self.conn.state().await
    }

    /// Access protocol operations. Returns `None` when not connected.
    #[allow(dead_code)]
    pub(crate) async fn requester(&self) -> Option<Arc<crate::opend::requester::OpendRequester>> {
        self.conn.requester().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn new_manager_is_idle() {
        let mgr = ConnectionManager::new(MooConfig::default());
        assert_eq!(mgr.state().await, ConnectionState::Idle);
    }

    #[tokio::test]
    async fn disconnect_idle_is_ok() {
        let mgr = ConnectionManager::new(MooConfig::default());
        assert!(mgr.disconnect().await.is_ok());
    }

    #[tokio::test]
    async fn double_disconnect_is_safe() {
        let mgr = ConnectionManager::new(MooConfig::default());
        let _ = mgr.disconnect().await;
        assert!(mgr.disconnect().await.is_ok());
    }

    #[tokio::test]
    async fn initialize_does_not_change_state() {
        let mgr = ConnectionManager::new(MooConfig::default());
        assert!(mgr.initialize().await.is_ok());
        assert_eq!(mgr.state().await, ConnectionState::Idle);
    }

    #[tokio::test]
    async fn connect_to_nonexistent_opend_fails() {
        let mgr = ConnectionManager::new(MooConfig {
            opend_port: 1,
            connect_timeout_ms: 100,
            request_timeout_ms: 500,
            ..MooConfig::default()
        });
        let result = mgr.connect().await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn manager_requester_is_none_when_not_connected() {
        let mgr = ConnectionManager::new(MooConfig::default());
        assert!(mgr.requester().await.is_none());
    }
}
