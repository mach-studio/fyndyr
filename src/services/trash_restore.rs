//! Restores top-level items from a freedesktop home Trash, without a copy/delete fallback.
//! Not a sandbox against concurrent path swaps.
use crate::file_systems::local::{rename_no_replace, FileSystemLocal};
use crate::file_systems::operations::{FileSystem, FsError, FsErrorKind, FsResult, PreviewRead};
use chrono::NaiveDateTime;
use std::ffi::OsString;
use std::fs::{self, File};
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashDetails {
    pub original_path: PathBuf,
    /// The specification stores a local wall-clock time, without a timezone.
    pub deletion_date: String,
}

#[derive(Clone, Debug)]
pub struct HomeTrash {
    files: PathBuf,
}

impl HomeTrash {
    /// Explicit paths keep fixtures independent of the real Trash.
    pub fn from_files(files: PathBuf) -> Self {
        Self { files }
    }

    pub fn for_current_user() -> Self {
        Self::from_files(crate::utils::get_os_trash())
    }

    /// For display only: nested children must be restored with their whole folder.
    pub fn is_item(&self, path: &Path) -> bool {
        path.parent() == Some(self.files.as_path())
            && path.file_name().is_some()
            && !path.components().any(|c| matches!(c, Component::ParentDir))
    }

    fn root(&self) -> FsResult<&Path> {
        self.files
            .parent()
            .ok_or_else(|| invalid(&self.files, "invalid Trash location"))
    }

    fn info_path(&self, item: &Path) -> FsResult<PathBuf> {
        if !self.is_item(item) {
            return Err(invalid(
                item,
                "Restore applies only to whole items directly inside the home Trash",
            ));
        }
        let mut name = item
            .file_name()
            .ok_or_else(|| invalid(item, "missing filename"))?
            .to_os_string();
        name.push(".trashinfo");
        Ok(self.root()?.join("info").join(name))
    }

    fn check_directories(&self) -> FsResult<()> {
        // Rejects payload or metadata directory links to other locations
        for path in [
            self.root()?.to_path_buf(),
            self.files.clone(),
            self.root()?.join("info"),
        ] {
            let metadata = fs::symlink_metadata(&path).map_err(|e| FsError::from_io(e, &path))?;
            if !metadata.is_dir() {
                return Err(invalid(
                    &path,
                    "Trash, files, and info must be real directories",
                ));
            }
        }
        Ok(())
    }

    pub fn details(&self, item: &Path) -> FsResult<TrashDetails> {
        self.check_directories()?;
        let info = self.info_path(item)?;
        let bytes = FileSystemLocal::new().read_preview(&info, PreviewRead::Whole(64 * 1024))
            .map_err(|e| invalid(item, format!("Cannot read Trash metadata at {}: {e}. Copy this item elsewhere to recover it manually", info.display())))?;
        parse_info(
            &bytes,
            self.root()?
                .parent()
                .ok_or_else(|| invalid(item, "invalid Trash base"))?,
            item,
        )
    }

    /// Restores by rename, preserving inode and metadata; a cross-device restore is refused and kept in Trash.
    pub fn restore(&self, item: &Path) -> FsResult<PathBuf> {
        self.restore_with(item, rename_no_replace, sync_directory, |path| {
            fs::remove_file(path)
        })
    }

    fn restore_with(
        &self,
        item: &Path,
        rename: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
        sync: impl Fn(&Path) -> std::io::Result<()>,
        remove_info: impl FnOnce(&Path) -> std::io::Result<()>,
    ) -> FsResult<PathBuf> {
        let details = self.details(item)?;
        let info = self.info_path(item)?;
        // Follows ancestor aliases, but never the payload's final link
        fs::symlink_metadata(item).map_err(|e| FsError::from_io(e, item))?;
        let parent = details
            .original_path
            .parent()
            .ok_or_else(|| invalid(item, "original parent is missing"))?;
        let resolved_parent = fs::canonicalize(parent).map_err(|e| invalid(item, format!(
            "Cannot restore to {}: the original parent folder is unavailable ({e}). Recreate or mount that folder, then try again", details.original_path.display()
        )))?;
        if !fs::metadata(&resolved_parent)
            .map_err(|e| FsError::from_io(e, &resolved_parent))?
            .is_dir()
        {
            return Err(invalid(item, "the original parent is not a folder"));
        }
        let destination = resolved_parent.join(
            details
                .original_path
                .file_name()
                .ok_or_else(|| invalid(item, "original filename is missing"))?,
        );
        let root_path = self.root()?;
        let root = fs::canonicalize(root_path).map_err(|e| FsError::from_io(e, root_path))?;
        if destination.starts_with(&root) {
            return Err(invalid(item, "the original location points back into Trash; copy the item elsewhere to recover it manually"));
        }
        // Treats even a broken destination link as a conflict; the exclusive rename catches later arrivals
        match fs::symlink_metadata(&destination) {
            Ok(_) => return Err(invalid(item, format!(
                "Cannot restore to {}: an item already exists there. Move or rename that item first; nothing was overwritten",
                details.original_path.display()
            ))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(FsError::from_io(error, &destination)),
        }
        // Also catches aliases spelled differently from the bin
        crate::services::trash_protection::TrashProtection::from_files(self.files.clone())
            .check_target(&FileSystemLocal::new(), &destination)?;
        rename(item, &destination).map_err(|e| {
            let message = match e.kind() {
                std::io::ErrorKind::AlreadyExists => format!("Cannot restore to {}: an item already exists there. Move or rename that item first; nothing was overwritten", details.original_path.display()),
                std::io::ErrorKind::CrossesDevices => format!("Cannot restore to {} across filesystems. The item and its metadata remain in Trash; copy the item out manually", details.original_path.display()),
                _ => format!("Could not restore to {}: {e}. Trash metadata was kept", details.original_path.display()),
            };
            invalid(item, message)
        })?;
        // After the move, never rolls back on cleanup failure; reports the exact location
        for path in [&resolved_parent, &self.files] {
            sync(path).map_err(|e| invalid(item, format!("Item restored to {}, but syncing the move failed: {e}. Its Trash metadata was kept", destination.display())))?;
        }
        remove_info(&info).map_err(|e| {
            invalid(
                item,
                format!(
                    "Item restored to {}, but its Trash metadata could not be removed at {}: {e}",
                    destination.display(),
                    info.display()
                ),
            )
        })?;
        sync(&self.root()?.join("info")).map_err(|e| {
            invalid(
                item,
                format!(
                    "Item restored to {}, but syncing Trash metadata cleanup failed: {e}",
                    destination.display()
                ),
            )
        })?;
        Ok(destination)
    }
}

fn sync_directory(path: &Path) -> std::io::Result<()> {
    File::open(path)?.sync_all()
}

fn invalid(path: &Path, message: impl Into<String>) -> FsError {
    // Other keeps the full recovery explanation in the error toast
    FsError::new(FsErrorKind::Other, path, message)
}

fn parse_info(bytes: &[u8], base: &Path, item: &Path) -> FsResult<TrashDetails> {
    let mut lines = bytes
        .split(|b| *b == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line));
    if lines.next() != Some(b"[Trash Info]".as_slice()) {
        return Err(invalid(
            item,
            "invalid Trash metadata header; copy this item out to recover it manually",
        ));
    }
    let mut path = None;
    let mut date = None;
    for line in lines {
        if path.is_none() {
            if let Some(value) = line.strip_prefix(b"Path=") {
                path = Some(value);
            }
        }
        if date.is_none() {
            if let Some(value) = line.strip_prefix(b"DeletionDate=") {
                date = Some(value);
            }
        }
    }
    let encoded = path.ok_or_else(|| {
        invalid(
            item,
            "Trash metadata has no original path; copy this item out to recover it manually",
        )
    })?;
    let decoded = decode_path(encoded)
        .ok_or_else(|| invalid(item, "Trash metadata contains an invalid original path"))?;
    if decoded.is_empty() || decoded.contains(&0) {
        return Err(invalid(
            item,
            "Trash metadata contains an empty path or NUL byte",
        ));
    }
    #[cfg(unix)]
    let path = {
        use std::os::unix::ffi::OsStringExt;
        PathBuf::from(OsString::from_vec(decoded))
    };
    #[cfg(not(unix))]
    let path = PathBuf::from(OsString::from(
        String::from_utf8(decoded).map_err(|_| invalid(item, "invalid path encoding"))?,
    ));
    if path.components().any(|c| matches!(c, Component::ParentDir)) || path.file_name().is_none() {
        return Err(invalid(
            item,
            "Trash metadata path must name an item and must not contain '..'",
        ));
    }
    let original_path = if path.is_absolute() {
        path
    } else {
        base.join(path)
    };
    let date = date
        .and_then(|date| std::str::from_utf8(date).ok())
        .ok_or_else(|| invalid(item, "Trash metadata has no valid deletion date"))?;
    if date.len() != 19 || NaiveDateTime::parse_from_str(date, "%Y-%m-%dT%H:%M:%S").is_err() {
        return Err(invalid(item, "Trash metadata has an invalid deletion date"));
    }
    Ok(TrashDetails {
        original_path,
        deletion_date: date.to_owned(),
    })
}

fn decode_path(encoded: &[u8]) -> Option<Vec<u8>> {
    let mut result = Vec::with_capacity(encoded.len());
    let mut i = 0;
    while i < encoded.len() {
        if encoded[i] == b'%' {
            let high = (*encoded.get(i + 1)? as char).to_digit(16)?;
            let low = (*encoded.get(i + 2)? as char).to_digit(16)?;
            result.push((high * 16 + low) as u8);
            i += 3;
        } else {
            // '+' is a literal filename byte, not a space
            result.push(encoded[i]);
            i += 1;
        }
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    struct Fixture {
        _temp: tempfile::TempDir,
        trash: HomeTrash,
        item: PathBuf,
        info: PathBuf,
        destination: PathBuf,
    }

    fn fixture() -> Fixture {
        let temp = tempfile::tempdir().unwrap();
        let files = temp.path().join("Trash/files");
        let info_dir = temp.path().join("Trash/info");
        fs::create_dir_all(&files).unwrap();
        fs::create_dir(&info_dir).unwrap();
        let destination = temp.path().join("restored");
        let item = files.join("item");
        let info = info_dir.join("item.trashinfo");
        fs::write(&item, b"keep").unwrap();
        fs::write(
            &info,
            format!(
                "[Trash Info]\nPath={}\nDeletionDate=2026-10-29T13:14:15\n",
                destination.display()
            ),
        )
        .unwrap();
        Fixture {
            _temp: temp,
            trash: HomeTrash::from_files(files),
            item,
            info,
            destination,
        }
    }

    #[test]
    fn competing_destination_appearing_at_rename_is_never_replaced() {
        let f = fixture();
        let result = f.trash.restore_with(
            &f.item,
            |from, to| {
                fs::write(to, b"competitor")?;
                rename_no_replace(from, to)
            },
            |_| Ok(()),
            |_| panic!("must not remove metadata"),
        );
        assert!(result.is_err());
        assert_eq!(fs::read(&f.destination).unwrap(), b"competitor");
        assert!(f.item.exists() && f.info.exists());
    }

    #[test]
    fn cross_device_failure_keeps_both_trash_files() {
        let f = fixture();
        let error = f
            .trash
            .restore_with(
                &f.item,
                |_, _| Err(io::ErrorKind::CrossesDevices.into()),
                |_| panic!("must not sync a failed move"),
                |_| panic!("must not remove metadata"),
            )
            .unwrap_err();
        assert!(error.message.contains("across filesystems"));
        assert!(f.item.exists() && f.info.exists());
        assert!(!f.destination.exists());
    }

    #[test]
    fn sync_failure_after_move_keeps_metadata_and_reports_restored_location() {
        for fail_at in [1, 2] {
            let f = fixture();
            let calls = std::cell::Cell::new(0);
            let error = f
                .trash
                .restore_with(
                    &f.item,
                    rename_no_replace,
                    |_| {
                        calls.set(calls.get() + 1);
                        if calls.get() == fail_at {
                            Err(io::ErrorKind::PermissionDenied.into())
                        } else {
                            Ok(())
                        }
                    },
                    |_| panic!("must keep metadata until both move directories are synced"),
                )
                .unwrap_err();
            assert!(error.message.contains(&f.destination.display().to_string()));
            assert!(f.destination.exists() && f.info.exists());
            assert!(!f.item.exists());
        }
    }

    #[test]
    fn metadata_cleanup_failure_does_not_roll_back_or_delete_the_restored_item() {
        let f = fixture();
        let error = f
            .trash
            .restore_with(
                &f.item,
                rename_no_replace,
                |_| Ok(()),
                |_| Err(io::ErrorKind::PermissionDenied.into()),
            )
            .unwrap_err();
        assert!(error.message.contains("restored to"));
        assert!(error.message.contains(&f.destination.display().to_string()));
        assert_eq!(fs::read(&f.destination).unwrap(), b"keep");
        assert!(f.info.exists());
        assert!(!f.item.exists());
    }

    #[test]
    fn final_sync_failure_reports_move_without_deleting_restored_item() {
        let f = fixture();
        let calls = std::cell::Cell::new(0);
        let error = f
            .trash
            .restore_with(
                &f.item,
                rename_no_replace,
                |_| {
                    calls.set(calls.get() + 1);
                    if calls.get() == 3 {
                        Err(io::ErrorKind::PermissionDenied.into())
                    } else {
                        Ok(())
                    }
                },
                |path| fs::remove_file(path),
            )
            .unwrap_err();
        assert!(error.message.contains("restored to"));
        assert!(f.destination.exists());
        assert!(!f.item.exists() && !f.info.exists());
    }
}
