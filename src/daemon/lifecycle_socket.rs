use std::path::Path;

#[cfg(unix)]
use std::os::unix::net::UnixStream;

use crate::MooError;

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
        if socket_has_live_owner(path) {
            return Err(MooError::ConnectFailed(format!(
                "IPC socket {} is already owned by a running daemon; stop it explicitly or choose a different MOO_IPC_SOCKET_PATH",
                path.display()
            )));
        }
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

/// Probe a Unix-domain endpoint without sending IPC data. A connect success
/// proves a process owns the path; connection refusal means a stale socket.
#[cfg(unix)]
fn socket_has_live_owner(path: &Path) -> bool {
    UnixStream::connect(path).is_ok()
}

#[cfg(not(unix))]
fn socket_has_live_owner(_path: &Path) -> bool {
    false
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

#[allow(clippy::items_after_test_module)]
#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn active_daemon_socket_is_not_unlinked_by_second_start() {
        let path =
            std::env::temp_dir().join(format!("moo-active-owner-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let error = prepare_socket_path(&path).unwrap_err();
        assert!(error
            .to_string()
            .contains("already owned by a running daemon"));
        assert!(path.exists(), "active daemon socket must remain reachable");
        drop(listener);
        std::fs::remove_file(&path).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn stale_socket_without_listener_is_recovered() {
        let path =
            std::env::temp_dir().join(format!("moo-stale-owner-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        drop(listener);
        prepare_socket_path(&path).unwrap();
        assert!(!path.exists());
    }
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
