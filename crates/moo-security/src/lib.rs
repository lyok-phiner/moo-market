//! Security helpers for bounded diagnostics and private local files.

use std::{
    fmt::Display,
    fs::{File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub const PRIVATE_FILE_MODE: u32 = 0o600;
pub const PRIVATE_SOCKET_MODE: u32 = 0o600;
pub const MAX_DIAGNOSTIC_ERROR_CHARS: usize = 512;

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Produce bounded diagnostic text and redact values following common secret labels.
pub fn safe_diagnostic_error(error: &dyn Display) -> String {
    redact_sensitive_text(&error.to_string(), MAX_DIAGNOSTIC_ERROR_CHARS)
}

/// Redact common `key=value` and `key: value` secret forms, then apply a character bound.
pub fn redact_sensitive_text(value: &str, max_chars: usize) -> String {
    const LABELS: &[&str] = &[
        "password",
        "passwd",
        "secret",
        "token",
        "api_key",
        "apikey",
        "authorization",
        "cookie",
        "session_key",
        "credential",
    ];

    let mut output = String::with_capacity(value.len().min(max_chars));
    let mut index = 0;
    while index < value.len() {
        let remaining = &value[index..];
        let lower = remaining.to_ascii_lowercase();
        let matched = LABELS.iter().find_map(|label| {
            lower
                .starts_with(label)
                .then(|| (*label, remaining[..label.len()].to_string()))
        });
        let Some((label, original)) = matched else {
            let character = remaining.chars().next().expect("non-empty remainder");
            output.push(character);
            index += character.len_utf8();
            continue;
        };

        output.push_str(&original);
        index += label.len();
        let suffix = &value[index..];
        let separator_len = suffix
            .char_indices()
            .take_while(|(_, character)| {
                character.is_whitespace() || matches!(character, '=' | ':')
            })
            .last()
            .map_or(0, |(offset, character)| offset + character.len_utf8());
        if separator_len == 0 {
            continue;
        }
        output.push_str(&suffix[..separator_len]);
        output.push_str("<redacted>");
        index += separator_len;
        while index < value.len() {
            let character = value[index..].chars().next().expect("non-empty remainder");
            if character.is_whitespace() || matches!(character, ',' | ';' | '&') {
                break;
            }
            index += character.len_utf8();
        }
    }

    let mut bounded: String = output.chars().take(max_chars).collect();
    if output.chars().count() > max_chars {
        bounded.push('…');
    }
    bounded
}

/// Atomically create a private file that must not already exist (O_EXCL).
/// Used for the daemon exclusive lock so a live daemon can never be
/// overwritten by a second start.
pub fn create_private_exclusive(path: impl AsRef<Path>) -> io::Result<File> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    set_private_create_mode(&mut options);
    let file = options.open(path)?;
    enforce_private_file_permissions(path)?;
    Ok(file)
}

pub fn open_private_append(path: impl AsRef<Path>) -> io::Result<File> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    set_private_create_mode(&mut options);
    let file = options.open(path)?;
    enforce_private_file_permissions(path)?;
    Ok(file)
}

pub fn append_private_bounded(
    path: impl AsRef<Path>,
    line: &str,
    max_file_bytes: u64,
    max_line_chars: usize,
) -> io::Result<bool> {
    let path = path.as_ref();
    if path.as_os_str().is_empty()
        || std::fs::metadata(path).is_ok_and(|metadata| metadata.len() >= max_file_bytes)
    {
        return Ok(false);
    }
    let bounded = redact_sensitive_text(line, max_line_chars);
    let mut file = open_private_append(path)?;
    writeln!(file, "{bounded}")?;
    file.flush()?;
    Ok(true)
}

pub fn write_private_atomic(path: impl AsRef<Path>, bytes: &[u8]) -> io::Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = private_temporary_path(path);
    let result = (|| {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        set_private_create_mode(&mut options);
        let mut file = options.open(&temporary)?;
        enforce_private_file_permissions(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&temporary, path)?;
        enforce_private_file_permissions(path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

fn private_temporary_path(path: &Path) -> PathBuf {
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("moo-data");
    path.with_file_name(format!(".{name}.tmp-{}-{sequence}", std::process::id()))
}

#[cfg(unix)]
fn set_private_create_mode(options: &mut OpenOptions) {
    use std::os::unix::fs::OpenOptionsExt;
    options.mode(PRIVATE_FILE_MODE);
}

#[cfg(not(unix))]
fn set_private_create_mode(_options: &mut OpenOptions) {}

#[cfg(unix)]
pub fn enforce_private_file_permissions(path: impl AsRef<Path>) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(PRIVATE_FILE_MODE))
}

#[cfg(not(unix))]
pub fn enforce_private_file_permissions(_path: impl AsRef<Path>) -> io::Result<()> {
    Ok(())
}

#[cfg(unix)]
pub fn enforce_private_socket_permissions(path: impl AsRef<Path>) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(PRIVATE_SOCKET_MODE))
}

#[cfg(not(unix))]
pub fn enforce_private_socket_permissions(_path: impl AsRef<Path>) -> io::Result<()> {
    Ok(())
}
