use crate::services::private_files::{create_private_dir, create_private_dir_all};
use std::io::{Error, ErrorKind};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Returns `~/.cache/fyndyr/remote` (or the platform's equivalent). Created 0700 on first write.
pub fn download_cache_root() -> Option<PathBuf> {
    Some(dirs::cache_dir()?.join("fyndyr").join("remote"))
}

/// Removes the old `~/.cache/Fyndyr` cache, which only held copies of remote files.
/// Does nothing on case-insensitive file systems (macOS), where old and new are the same folder. Links are removed as links.
pub fn remove_old_download_cache(cache_dir: &Path) -> std::io::Result<bool> {
    let old = cache_dir.join("Fyndyr");
    let new = cache_dir.join("fyndyr");
    let Ok(old_meta) = std::fs::symlink_metadata(&old) else {
        return Ok(false);
    };
    if !old_meta.file_type().is_dir() {
        return Ok(false);
    }
    if let Ok(new_meta) = std::fs::symlink_metadata(&new) {
        if same_file(&old_meta, &new_meta) {
            return Ok(false);
        }
    }
    clear_download_cache(&old)?;
    std::fs::remove_dir(&old)?;
    Ok(true)
}

#[cfg(unix)]
fn same_file(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.dev() == b.dev() && a.ino() == b.ino()
}

#[cfg(not(unix))]
fn same_file(_a: &std::fs::Metadata, _b: &std::fs::Metadata) -> bool {
    true
}

/// Returns the local copy path of `remote` from `host`: `root/<host>/<hash of the remote path>/<file name>`.
/// `None` if the path names no file. Only plain names are used, so the copy stays under `root`.
pub fn download_cache_path(root: &Path, host: &str, remote: &Path) -> Option<PathBuf> {
    let host: String = host
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if host.is_empty() || host.chars().all(|c| c == '.') {
        return None;
    }

    // Normalizes the remote path, so "/a/./b" and "/a/b" share a copy
    let mut key: Vec<u8> = Vec::new();
    let mut name = None;
    for component in remote.components() {
        match component {
            Component::Normal(part) => {
                key.push(b'/');
                key.extend_from_slice(part.as_encoded_bytes());
                name = Some(part);
            }
            Component::ParentDir => return None,
            Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
        }
    }
    let name = name?;
    Some(
        root.join(host)
            .join(format!("{:016x}", path_hash(&key)))
            .join(name),
    )
}

/// Returns the 64-bit FNV-1a hash, which is stable across builds. Not for security.
fn path_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Creates the folders between `root` and `to` (not `to`), checking each is a real folder and not a link,
/// so a download can't be written outside the cache. `to` must be under `root`.
/// `root` is created if missing; it and its parents belong to the user and may be links.
pub fn prepare_download_folder(root: &Path, to: &Path) -> std::io::Result<()> {
    let outside = || {
        Error::new(
            ErrorKind::InvalidInput,
            format!("{} isn't in the download cache", to.display()),
        )
    };
    let below = to.strip_prefix(root).map_err(|_| outside())?;
    let mut parts: Vec<_> = below.components().collect();
    if parts.pop().is_none() {
        return Err(outside());
    }

    // Makes the cache private (0700), whatever the umask
    create_private_dir_all(root)?;
    let mut folder = root.to_path_buf();
    for part in parts {
        let Component::Normal(name) = part else {
            return Err(outside());
        };
        folder.push(name);
        create_private_dir(&folder)?;
        let metadata = std::fs::symlink_metadata(&folder)?;
        if !metadata.file_type().is_dir() {
            return Err(Error::other(format!(
                "{} in the download cache isn't a folder",
                folder.display()
            )));
        }
    }
    Ok(())
}

/// Age after which a partial download (".name.<id>.part" or ".name.<id>.old") counts as abandoned
/// and no longer protects its folder from removal.
pub const STALE_PARTIAL: Duration = Duration::from_secs(60 * 60);

/// One cached copy's folder, `root/<host>/<hash>/`, holding the file or folder under its own name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CachedDownload {
    pub folder: PathBuf,
    /// Bytes of everything in the folder, links counted as themselves.
    pub bytes: u64,
    /// When the folder last changed, i.e. when its copy was put in place.
    pub downloaded: SystemTime,
    /// A download into it is still being written.
    pub in_flight: bool,
}

/// What `trim_download_cache` did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheTrim {
    /// Copies removed, oldest first.
    pub removed: Vec<PathBuf>,
    /// Bytes the cache holds now.
    pub bytes: u64,
}

/// Returns the cached copies under `root`, in no order. Only real folders are entered; links are skipped.
pub fn cached_downloads(root: &Path) -> std::io::Result<Vec<CachedDownload>> {
    let mut downloads = Vec::new();
    let now = SystemTime::now();
    for host in real_folders(root)? {
        for folder in real_folders(&host)? {
            let downloaded = std::fs::symlink_metadata(&folder)?
                .modified()
                .unwrap_or(SystemTime::UNIX_EPOCH);
            let mut in_flight = false;
            for entry in std::fs::read_dir(&folder)? {
                let entry = entry?;
                if is_partial_name(&entry.file_name().to_string_lossy()) {
                    let written = entry
                        .metadata()
                        .and_then(|m| m.modified())
                        .unwrap_or(SystemTime::UNIX_EPOCH);
                    let age = now.duration_since(written).unwrap_or_default();
                    in_flight |= age < STALE_PARTIAL;
                }
            }
            downloads.push(CachedDownload {
                bytes: tree_bytes(&folder),
                folder,
                downloaded,
                in_flight,
            });
        }
    }
    Ok(downloads)
}

/// Trims the cache under `root` to `max_bytes` by removing the oldest copies first.
/// Copies in `keep` and in-progress downloads are never removed, so the cache may stay over the limit.
/// Empty host folders are removed too. Errors are logged.
pub fn trim_download_cache(root: &Path, max_bytes: u64, keep: &[PathBuf]) -> CacheTrim {
    let mut downloads = match cached_downloads(root) {
        Ok(downloads) => downloads,
        Err(e) if e.kind() == ErrorKind::NotFound => return CacheTrim::default(),
        Err(e) => {
            tracing::warn!("Couldn't look through the download cache: {e}");
            return CacheTrim::default();
        }
    };
    let mut trim = CacheTrim {
        removed: Vec::new(),
        bytes: downloads.iter().map(|d| d.bytes).sum(),
    };
    if trim.bytes <= max_bytes {
        return trim;
    }
    downloads.sort_by_key(|d| d.downloaded);
    for download in downloads {
        if trim.bytes <= max_bytes {
            break;
        }
        if download.in_flight || keep.contains(&download.folder) {
            continue;
        }
        match std::fs::remove_dir_all(&download.folder) {
            Ok(()) => {
                trim.bytes = trim.bytes.saturating_sub(download.bytes);
                if let Some(host) = download.folder.parent() {
                    let _ = std::fs::remove_dir(host);
                }
                trim.removed.push(download.folder);
            }
            Err(e) => tracing::warn!(
                "Couldn't remove {} from the download cache: {e}",
                download.folder.display()
            ),
        }
    }
    trim
}

/// Empties the cache under `root` (`clear_download_cache_on_quit`), keeping the cache folder itself.
/// Links are removed as links, never their targets.
pub fn clear_download_cache(root: &Path) -> std::io::Result<()> {
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let mut first_error = None;
    for entry in entries {
        let path = entry?.path();
        let result = match std::fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_dir() => std::fs::remove_dir_all(&path),
            Ok(_) => std::fs::remove_file(&path),
            Err(e) => Err(e),
        };
        if let Err(e) = result {
            tracing::warn!(
                "Couldn't remove {} from the download cache: {e}",
                path.display()
            );
            first_error.get_or_insert(e);
        }
    }
    first_error.map_or(Ok(()), Err)
}

/// Runs `remove_old_download_cache` for this user on its own thread.
pub fn remove_old_download_cache_in_background() {
    let Some(cache_dir) = dirs::cache_dir() else {
        return;
    };
    std::thread::spawn(move || match remove_old_download_cache(&cache_dir) {
        Ok(true) => tracing::info!("Removed the old download cache (~/.cache/Fyndyr)"),
        Ok(false) => {}
        Err(e) => tracing::warn!("Couldn't remove the old download cache: {e}"),
    });
}

/// Trims the cache on its own thread, so a big cache doesn't hold up the window.
/// Does nothing without a limit or a cache folder.
pub fn trim_download_cache_in_background(max_bytes: Option<u64>, keep: Vec<PathBuf>) {
    let (Some(max_bytes), Some(root)) = (max_bytes, download_cache_root()) else {
        return;
    };
    std::thread::spawn(move || {
        let trim = trim_download_cache(&root, max_bytes, &keep);
        if !trim.removed.is_empty() {
            tracing::info!(
                "Removed {} old downloads from the download cache; it holds {} bytes",
                trim.removed.len(),
                trim.bytes
            );
        }
    });
}

/// Returns the copy's folder (`root/<host>/<hash>`) of a download placed at `to`.
pub fn cached_download_folder(to: &Path) -> Option<PathBuf> {
    to.parent().map(Path::to_path_buf)
}

/// Returns the real folders (not links) in `folder`.
fn real_folders(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut folders = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            folders.push(entry.path());
        }
    }
    Ok(folders)
}

/// Returns whether a name is a partial download, ".name.<32 hex digits>.part" or ".old" (see `run_download`).
fn is_partial_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix('.') else {
        return false;
    };
    let mut parts = rest.rsplitn(3, '.');
    let (Some(extension), Some(id), Some(_)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    matches!(extension, "part" | "old")
        && id.len() == 32
        && id.chars().all(|c| c.is_ascii_hexdigit())
}

/// Returns the bytes under `path`, without following links; unreadable items count as zero.
fn tree_bytes(path: &Path) -> u64 {
    let mut bytes = 0;
    let mut pending = vec![path.to_path_buf()];
    while let Some(path) = pending.pop() {
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.file_type().is_dir() {
            if let Ok(entries) = std::fs::read_dir(&path) {
                pending.extend(entries.flatten().map(|e| e.path()));
            }
        } else {
            bytes += metadata.len();
        }
    }
    bytes
}

/// Returns the `com.apple.quarantine` value browsers use: flags, time in hex seconds, the downloading app and an event ID.
#[cfg(any(target_os = "macos", test))]
fn quarantine_value(now: std::time::SystemTime) -> String {
    let seconds = now
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    let event = uuid::Uuid::new_v4().hyphenated().to_string().to_uppercase();
    format!("0081;{seconds:08x};Fyndyr;{event}")
}

/// Marks a finished download with `com.apple.quarantine` on macOS, as browsers do, so Gatekeeper checks it before first run.
/// Does nothing on other platforms.
#[cfg(target_os = "macos")]
pub fn quarantine_download(path: &Path) -> std::io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let value = quarantine_value(std::time::SystemTime::now());
    let mark = |path: &Path| -> std::io::Result<()> {
        let c_path = CString::new(path.as_os_str().as_bytes())
            .map_err(|_| Error::new(ErrorKind::InvalidInput, "path contains a NUL byte"))?;
        // SAFETY: the path and attribute name are NUL terminated and the
        // value's length is given; all outlive the call
        let result = unsafe {
            libc::setxattr(
                c_path.as_ptr(),
                c"com.apple.quarantine".as_ptr(),
                value.as_ptr().cast(),
                value.len(),
                0,
                libc::XATTR_NOFOLLOW,
            )
        };
        if result == 0 {
            Ok(())
        } else {
            Err(Error::last_os_error())
        }
    };
    let mut pending = vec![path.to_path_buf()];
    while let Some(path) = pending.pop() {
        let kind = std::fs::symlink_metadata(&path)?.file_type();
        if kind.is_symlink() {
            continue;
        }
        mark(&path)?;
        if kind.is_dir() {
            for entry in std::fs::read_dir(&path)? {
                pending.push(entry?.path());
            }
        }
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn quarantine_download(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    #[test]
    fn partial_names_are_the_ones_downloads_write() {
        let id = "0123456789abcdef0123456789abcdef";
        assert!(is_partial_name(&format!(".notes.txt.{id}.part")));
        assert!(is_partial_name(&format!(".notes.{id}.old")));
        assert!(!is_partial_name("notes.txt"));
        assert!(!is_partial_name(".bashrc"));
        assert!(!is_partial_name(".notes.part"));
        assert!(!is_partial_name(&format!(".notes.{id}.txt")));
    }

    #[test]
    fn quarantine_value_is_a_download_mark_by_fyndyr() {
        let value = quarantine_value(UNIX_EPOCH + Duration::from_secs(0x5991_b778));
        let fields: Vec<&str> = value.split(';').collect();
        assert_eq!(fields[..3], ["0081", "5991b778", "Fyndyr"]);
        assert_eq!(fields[3].len(), 36);
        assert_eq!(fields[3], fields[3].to_uppercase());
    }
}
