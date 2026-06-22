use std::path::{Path, PathBuf};

use crate::{
    daemon::{DaemonService, PersistedSubscription},
    MooError, Security, SubType,
};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaemonRuntimeConfig {
    pub ipc_socket_path: PathBuf,
    pub subscription_state_path: PathBuf,
    pub log_level: String,
}

impl Default for DaemonRuntimeConfig {
    fn default() -> Self {
        Self {
            ipc_socket_path: PathBuf::from("/tmp/moo.sock"),
            subscription_state_path: PathBuf::from("data/subscriptions.json"),
            log_level: "info".to_string(),
        }
    }
}

impl DaemonRuntimeConfig {
    pub const IPC_SOCKET_PATH_ENV: &'static str = "MOO_IPC_SOCKET_PATH";
    pub const SUBSCRIPTION_STATE_PATH_ENV: &'static str = "MOO_SUBSCRIPTION_STATE_PATH";
    pub const LOG_LEVEL_ENV: &'static str = "MOO_LOG_LEVEL";

    pub fn from_env() -> Result<Self, MooError> {
        let mut config = Self::default();
        if let Ok(path) = std::env::var(Self::IPC_SOCKET_PATH_ENV) {
            if path.trim().is_empty() {
                return Err(MooError::InvalidConfig(format!(
                    "{} is empty",
                    Self::IPC_SOCKET_PATH_ENV
                )));
            }
            config.ipc_socket_path = PathBuf::from(path);
        }
        if let Ok(path) = std::env::var(Self::SUBSCRIPTION_STATE_PATH_ENV) {
            if path.trim().is_empty() {
                return Err(MooError::InvalidConfig(format!(
                    "{} is empty",
                    Self::SUBSCRIPTION_STATE_PATH_ENV
                )));
            }
            config.subscription_state_path = PathBuf::from(path);
        }
        if let Ok(level) = std::env::var(Self::LOG_LEVEL_ENV).or_else(|_| std::env::var("RUST_LOG"))
        {
            if level.trim().is_empty() {
                return Err(MooError::InvalidConfig(format!(
                    "{} is empty",
                    Self::LOG_LEVEL_ENV
                )));
            }
            config.log_level = level;
        }
        Ok(config)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaemonStatus {
    pub stats: crate::daemon::DaemonStats,
    pub subscriber_count: usize,
    pub subscription_count: usize,
    pub pending_unsubscribe_count: usize,
}

pub fn prepare_socket_path(path: impl AsRef<Path>) -> Result<(), MooError> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| {
            MooError::Internal(format!(
                "failed to create IPC socket parent {}: {err}",
                parent.display()
            ))
        })?;
    }
    if !path.exists() {
        return Ok(());
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|err| {
        MooError::Internal(format!(
            "failed to inspect existing IPC socket path {}: {err}",
            path.display()
        ))
    })?;
    if is_socket_file(&metadata) {
        std::fs::remove_file(path).map_err(|err| {
            MooError::Internal(format!(
                "failed to remove stale IPC socket {}: {err}",
                path.display()
            ))
        })?;
        Ok(())
    } else {
        Err(MooError::InvalidConfig(format!(
            "IPC socket path {} exists and is not a Unix socket; refusing to delete it",
            path.display()
        )))
    }
}

pub fn cleanup_socket_path(path: impl AsRef<Path>) -> Result<(), MooError> {
    let path = path.as_ref();
    if !path.exists() {
        return Ok(());
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|err| {
        MooError::Internal(format!(
            "failed to inspect IPC socket path {} during cleanup: {err}",
            path.display()
        ))
    })?;
    if is_socket_file(&metadata) {
        std::fs::remove_file(path).map_err(|err| {
            MooError::Internal(format!(
                "failed to cleanup IPC socket {}: {err}",
                path.display()
            ))
        })?;
    }
    Ok(())
}

#[cfg(unix)]
fn is_socket_file(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::FileTypeExt;
    metadata.file_type().is_socket()
}

#[cfg(not(unix))]
fn is_socket_file(_metadata: &std::fs::Metadata) -> bool {
    false
}

pub fn load_persisted_subscriptions_for_startup(
    path: impl AsRef<Path>,
) -> Result<Vec<PersistedSubscription>, MooError> {
    DaemonService::load_persisted_subscriptions(path)
}

pub async fn restore_persisted_subscriptions(
    service: &DaemonService,
    entries: Vec<PersistedSubscription>,
) -> Result<(), MooError> {
    let interests = entries
        .into_iter()
        .map(|entry| (entry.security, entry.sub_type))
        .collect::<Vec<(Security, SubType)>>();
    service.restore_global_subscriptions(interests).await
}
