use std::path::Path;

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
