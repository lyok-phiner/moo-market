use std::fmt;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::opend::init_connect::{self, InitConnectInfo};
use crate::opend::rate_limit::OpendRateLimitManager;
use crate::opend::requester::OpendRequester;
use crate::opend_connection::error::ConnectionError;
use crate::opend_connection::state::ConnectionState;
use crate::transport::OpendTransport;
use crate::MooConfig;

/// Wraps the OpenD session handle. Owns transport, rate-limiter, and requester.
/// Exposes no business logic — only lifecycle operations.
pub(crate) struct OpenDConnection {
    state: ConnectionState,
    transport: Option<Arc<OpendTransport>>,
    rate_limits: Option<Arc<OpendRateLimitManager>>,
    requester: Option<Arc<OpendRequester>>,
    init_info: Option<Arc<InitConnectInfo>>,
}

impl fmt::Debug for OpenDConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenDConnection")
            .field("state", &self.state)
            .field(
                "transport",
                &self.transport.as_ref().map(|_| "OpendTransport"),
            )
            .field(
                "init_info",
                &self
                    .init_info
                    .as_ref()
                    .map(|i| (i.server_version.as_deref(), i.conn_id)),
            )
            .finish()
    }
}

impl OpenDConnection {
    pub fn new() -> Self {
        Self {
            state: ConnectionState::Idle,
            transport: None,
            rate_limits: None,
            requester: None,
            init_info: None,
        }
    }

    pub fn state(&self) -> ConnectionState {
        self.state
    }
    fn set_state(&mut self, new: ConnectionState) {
        self.state = new;
    }

    /// Establish the OpenD session (transport + rate-limiter + handshake).
    pub async fn open(&mut self, config: &MooConfig) -> Result<(), ConnectionError> {
        if !self.state.can_connect() {
            return Err(ConnectionError::AlreadyConnected { state: self.state });
        }
        self.set_state(ConnectionState::Connecting);

        let transport =
            OpendTransport::connect(config)
                .await
                .map_err(|e| ConnectionError::TransportError {
                    message: e.to_string(),
                })?;
        let transport = Arc::new(transport);

        let rate_limits = Arc::new(
            OpendRateLimitManager::new(crate::opend::OpendRateLimitConfig::default()).map_err(
                |e| ConnectionError::InitFailed {
                    message: e.to_string(),
                },
            )?,
        );

        let requester = Arc::new(OpendRequester::new(
            Arc::clone(&transport),
            Arc::clone(&rate_limits),
        ));

        let init = init_connect::init_connect(&requester).await.map_err(|e| {
            ConnectionError::InitFailed {
                message: e.to_string(),
            }
        })?;

        self.transport = Some(transport);
        self.rate_limits = Some(rate_limits);
        self.requester = Some(requester);
        self.init_info = Some(Arc::new(init));
        self.set_state(ConnectionState::Connected);
        Ok(())
    }

    /// Tear down session. Idempotent once disconnected.
    pub fn close(&mut self) -> Result<(), ConnectionError> {
        if !self.state.can_disconnect() && self.state != ConnectionState::Connecting {
            return match self.state {
                ConnectionState::Idle => {
                    self.set_state(ConnectionState::Disconnected);
                    Ok(())
                }
                ConnectionState::Disconnected => Ok(()),
                _ => Err(ConnectionError::NotConnected { state: self.state }),
            };
        }
        self.transport = None;
        self.rate_limits = None;
        self.requester = None;
        self.init_info = None;
        self.set_state(ConnectionState::Disconnected);
        Ok(())
    }

    #[allow(dead_code)]
    pub fn requester(&self) -> Option<Arc<OpendRequester>> {
        self.requester.as_ref().map(Arc::clone)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct SafeOpenDConnection {
    inner: Arc<Mutex<OpenDConnection>>,
}

impl SafeOpenDConnection {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(OpenDConnection::new())),
        }
    }

    pub async fn open(&self, config: &MooConfig) -> Result<(), ConnectionError> {
        self.inner.lock().await.open(config).await
    }

    pub async fn close(&self) -> Result<(), ConnectionError> {
        self.inner.lock().await.close()
    }

    pub async fn state(&self) -> ConnectionState {
        self.inner.lock().await.state()
    }

    #[allow(dead_code)]
    pub async fn requester(&self) -> Option<Arc<OpendRequester>> {
        self.inner.lock().await.requester()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn new_connection_is_idle() {
        let conn = OpenDConnection::new();
        assert_eq!(conn.state(), ConnectionState::Idle);
    }

    #[tokio::test]
    async fn close_idle_is_ok() {
        let mut conn = OpenDConnection::new();
        assert!(conn.close().is_ok());
        assert_eq!(conn.state(), ConnectionState::Disconnected);
    }

    #[tokio::test]
    async fn double_close_is_safe() {
        let mut conn = OpenDConnection::new();
        let _ = conn.close();
        assert!(conn.close().is_ok());
    }

    #[tokio::test]
    async fn safe_connection_wraps_inner() {
        let safe = SafeOpenDConnection::new();
        assert_eq!(safe.state().await, ConnectionState::Idle);
        assert!(safe.close().await.is_ok());
    }
}
