use std::{path::PathBuf, sync::Arc};

use tokio::net::UnixListener;

use crate::daemon::{prepare_socket_path, DaemonService};
use crate::ipc::serve_connection;
use moo::MooError;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IpcServerConfig {
    pub socket_path: PathBuf,
}

impl Default for IpcServerConfig {
    fn default() -> Self {
        Self {
            socket_path: PathBuf::from("/tmp/moo.sock"),
        }
    }
}

impl IpcServerConfig {
    pub const SOCKET_PATH_ENV: &'static str = "MOO_IPC_SOCKET_PATH";

    pub fn from_env() -> Result<Self, MooError> {
        if let Ok(path) = std::env::var(Self::SOCKET_PATH_ENV) {
            if path.trim().is_empty() {
                return Err(MooError::InvalidConfig(format!(
                    "{} is empty",
                    Self::SOCKET_PATH_ENV
                )));
            }
            Ok(Self {
                socket_path: PathBuf::from(path),
            })
        } else {
            Ok(Self::default())
        }
    }
}

pub struct IpcServer {
    service: Arc<DaemonService>,
    config: IpcServerConfig,
}

impl IpcServer {
    pub fn new(service: Arc<DaemonService>, config: IpcServerConfig) -> Self {
        Self { service, config }
    }

    pub async fn run(self) -> Result<(), MooError> {
        prepare_socket_path(&self.config.socket_path)?;
        let listener = UnixListener::bind(&self.config.socket_path)
            .map_err(|err| MooError::ConnectFailed(err.to_string()))?;
        moo::security::enforce_private_socket_permissions(&self.config.socket_path)
            .map_err(|err| MooError::ConnectFailed(err.to_string()))?;
        tracing::info!(socket_path = %self.config.socket_path.display(), "IPC server listening");
        loop {
            let (stream, _addr) = listener
                .accept()
                .await
                .map_err(|err| MooError::ConnectFailed(err.to_string()))?;
            tracing::info!("accepted IPC client connection");
            let service = Arc::clone(&self.service);
            tokio::spawn(async move {
                if let Err(err) = serve_connection(service, stream).await {
                    tracing::warn!(error = %err, "IPC client session ended with protocol or service error");
                }
            });
        }
    }
}
