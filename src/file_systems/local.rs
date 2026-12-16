use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::metadata::PathMetadata;
use crate::file_systems::operations::{
    copied_mode, EntryType, FileSystem, FileSystemId, FileWriter, FsError, FsErrorKind, FsResult,
    PreviewRead, RemoveStep,
};
use crate::file_systems::transfer_metadata as crate_meta;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// The local file system.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileSystemLocal;

impl FileSystemLocal {
    pub fn new() -> Self {
        Self {}
    }
}

/// Returns `Ok(None)` when nothing is at the path.
fn optional<T>(result: io::Result<T>, path: &Path) -> FsResult<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(FsError::from_io(e, path)),
    }
}

/// Renames `from` to `to` unless something is at `to`, atomically where the system supports it,
/// so nothing at `to` is ever replaced; that fails with `ErrorKind::AlreadyExists`.
/// Moving across devices fails with `ErrorKind::CrossesDevices`.
pub fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    match rename_exclusive(from, to) {
        Err(e) if cant_rename_exclusive(&e) => rename_without_exclusive(from, to),
        result => result,
    }
}

/// The file system (or system) has no exclusive rename.
fn cant_rename_exclusive(error: &io::Error) -> bool {
    #[cfg(unix)]
    if let Some(libc::EINVAL | libc::ENOSYS | libc::ENOTSUP) = error.raw_os_error() {
        return true;
    }
    error.kind() == io::ErrorKind::Unsupported
}

/// Falls back to a hard link when exclusive rename is unavailable: the link reserves the
/// destination without replacing anything, then the source is unlinked.
/// Directories and file systems without hard links fail rather than check and then use a replacing rename.
/// Not atomic: both names exist until the source is removed.
pub fn rename_without_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    rename_by_link(
        from,
        to,
        |from, to| fs::hard_link(from, to),
        |from| fs::remove_file(from),
    )
}

fn rename_by_link(
    from: &Path,
    to: &Path,
    link: impl FnOnce(&Path, &Path) -> io::Result<()>,
    unlink: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    if fs::symlink_metadata(from)?.is_dir() {
        // Only classifies the error for an existing target; nothing replacing follows
        match fs::symlink_metadata(to) {
            Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "this filesystem cannot safely rename folders without replacing a destination",
        ));
    }

    // Keeps errors such as CrossesDevices (the caller copies then deletes) and AlreadyExists; never retries with a plain rename.
    link(from, to)?;

    unlink(from).map_err(|error| {
        // Doesn't unlink `to` to roll back, since another process may have replaced it; keeps the link and reports it.
        io::Error::new(
            error.kind(),
            format!(
                "could not remove source {}: {error}; a linked copy was created at {}",
                from.display(),
                to.display()
            ),
        )
    })
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (c_path(from)?, c_path(to)?);
    // SAFETY: both paths are NUL terminated and live until the call returns.
    // Uses the syscall rather than glibc's wrapper, so it builds against musl too.
    let result = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (c_path(from)?, c_path(to)?);
    // SAFETY: both paths are NUL terminated and live until the call returns
    let result = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Elsewhere the hard-link fallback is used.
#[cfg(not(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
)))]
fn rename_exclusive(_from: &Path, _to: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
))]
fn c_path(path: &Path) -> io::Result<std::ffi::CString> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains a NUL byte"))
}

/// Creates a new file at `path` (failing if it exists) with the read, write and execute bits of `mode`,
/// lowered by the umask, so a copy never gets set-ID bits or more access than the umask allows.
#[cfg(unix)]
fn create_new(path: &Path, mode: u32) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(copied_mode(mode))
        .open(path)
}

#[cfg(not(unix))]
fn create_new(path: &Path, _mode: u32) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// Returns whether `path` is a Trash folder that listings leave out: `.Trash`, `.Trash-<uid>` or `.Trashes`
/// at the top of a volume, or `~/.Trash`. A `.Trash` elsewhere is the user's and is listed.
pub fn is_volume_trash(folder: &Path, item: &Path) -> bool {
    let Some(name) = item.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let is_trash_name = name == ".Trash"
        || name == ".Trashes"
        || name
            .strip_prefix(".Trash-")
            .is_some_and(|uid| !uid.is_empty() && uid.bytes().all(|b| b.is_ascii_digit()));
    if !is_trash_name {
        return false;
    }
    if cfg!(target_os = "macos") && name == ".Trash" && dirs::home_dir().as_deref() == Some(folder)
    {
        return true;
    }
    is_volume_root(folder)
}

/// Returns whether `folder` is the top of a file system: "/" or a mount point (a different device from its parent).
pub fn is_volume_root(folder: &Path) -> bool {
    let Some(parent) = folder.parent() else {
        return true;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (fs::metadata(folder), fs::metadata(parent)) {
            (Ok(here), Ok(above)) => here.dev() != above.dev() || here.ino() == above.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        let _ = parent;
        false
    }
}

impl FileSystem for FileSystemLocal {
    fn id(&self) -> FileSystemId {
        FileSystemId::Local
    }

    fn directory_is_empty(&self, path: &Path) -> FsResult<bool> {
        let metadata = fs::symlink_metadata(path).map_err(|e| FsError::from_io(e, path))?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(FsError::new(
                FsErrorKind::NotADirectory,
                path,
                "not a real directory",
            ));
        }
        let mut entries = fs::read_dir(path).map_err(|e| FsError::from_io(e, path))?;
        match entries.next() {
            None => Ok(true),
            Some(Ok(_)) => Ok(false),
            Some(Err(error)) => Err(FsError::from_io(error, path)),
        }
    }

    fn list_dir(&self, path: &Path) -> FsResult<Vec<FileSystemEntry>> {
        let mut entries = Vec::new();

        for entry in fs::read_dir(path).map_err(|e| FsError::from_io(e, path))? {
            let entry = entry.map_err(|e| FsError::from_io(e, path))?;
            let path_buf = entry.path();
            if is_volume_trash(path, &path_buf) {
                continue;
            }
            // Describes a link itself, not its target. An item that can't be looked at is left out rather than failing the listing.
            let meta = match entry.metadata() {
                Ok(meta) => meta,
                Err(e) => {
                    tracing::debug!("skipping {} in the listing: {e}", path_buf.display());
                    continue;
                }
            };
            entries.push(FileSystemEntry::from_local(path_buf, meta));
        }

        Ok(entries)
    }

    fn metadata(&self, path: &Path) -> FsResult<Option<PathMetadata>> {
        Ok(optional(fs::symlink_metadata(path), path)?
            .map(|metadata| PathMetadata::from_local(metadata, path)))
    }

    fn capture_transfer_metadata(&self, path: &Path) -> FsResult<crate_meta::TransferMetadata> {
        crate::file_systems::transfer_metadata::capture(path)
    }

    fn apply_transfer_metadata(
        &self,
        path: &Path,
        metadata: &crate_meta::TransferMetadata,
        strict: bool,
    ) -> FsResult<()> {
        crate::file_systems::transfer_metadata::apply(path, metadata, strict)
    }

    fn entry_type(&self, path: &Path) -> FsResult<Option<EntryType>> {
        Ok(optional(fs::symlink_metadata(path), path)?.map(|meta| {
            let file_type = meta.file_type();
            if file_type.is_symlink() {
                EntryType::Symlink
            } else if file_type.is_dir() {
                EntryType::Dir
            } else {
                EntryType::File
            }
        }))
    }

    fn canonicalize(&self, path: &Path) -> FsResult<PathBuf> {
        fs::canonicalize(path).map_err(|e| FsError::from_io(e, path))
    }

    fn create_file(&self, path: &Path) -> FsResult<()> {
        tracing::debug!("creating: {}", path.display());
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| FsError::from_io(e, path))?;
        Ok(())
    }

    fn create_dir(&self, path: &Path) -> FsResult<()> {
        tracing::debug!("creating: {}", path.display());
        fs::create_dir(path).map_err(|e| FsError::from_io(e, path))
    }

    fn create_copy_dir(&self, path: &Path, mode: u32) -> FsResult<()> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new()
                .mode(copied_mode(mode) | 0o700)
                .create(path)
                .map_err(|e| FsError::from_io(e, path))
        }
        #[cfg(not(unix))]
        {
            let _ = mode;
            self.create_dir(path)
        }
    }

    fn finish_copy_dir(&self, path: &Path, mode: u32) -> FsResult<()> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let current = fs::symlink_metadata(path).map_err(|e| FsError::from_io(e, path))?;
            // Keeps the umask restrictions from when the copy was created.
            let permissions =
                fs::Permissions::from_mode(current.permissions().mode() & copied_mode(mode));
            fs::set_permissions(path, permissions).map_err(|e| FsError::from_io(e, path))
        }
        #[cfg(not(unix))]
        {
            let _ = (path, mode);
            Ok(())
        }
    }

    fn rename(&self, from: &Path, to: &Path) -> FsResult<()> {
        tracing::debug!("renaming: {}, to: {}", from.display(), to.display());
        // Never retries with a plain rename, even if both names share an inode: the destination can change after that check.
        let result = rename_no_replace(from, to);
        result.map_err(|e| match e.kind() {
            io::ErrorKind::AlreadyExists => FsError::already_exists(to),
            _ => FsError::from_io(e, to),
        })
    }

    fn open_reader(&self, path: &Path) -> FsResult<Box<dyn Read + Send>> {
        let file = File::open(path).map_err(|e| FsError::from_io(e, path))?;
        Ok(Box::new(file))
    }

    fn create_writer(&self, path: &Path, mode: u32) -> FsResult<Box<dyn FileWriter>> {
        let file = create_new(path, mode).map_err(|e| FsError::from_io(e, path))?;
        Ok(Box::new(file))
    }

    fn read_link(&self, path: &Path) -> FsResult<PathBuf> {
        fs::read_link(path).map_err(|e| FsError::from_io(e, path))
    }

    #[cfg(unix)]
    fn create_symlink(&self, target: &Path, link: &Path) -> FsResult<()> {
        std::os::unix::fs::symlink(target, link).map_err(|e| FsError::from_io(e, link))
    }

    #[cfg(not(unix))]
    fn create_symlink(&self, _target: &Path, link: &Path) -> FsResult<()> {
        Err(FsError::unsupported(link, "Creating symbolic links"))
    }

    fn remove_file(&self, path: &Path) -> FsResult<()> {
        fs::remove_file(path).map_err(|e| FsError::from_io(e, path))
    }

    fn remove_dir(&self, path: &Path) -> FsResult<()> {
        fs::remove_dir(path).map_err(|e| FsError::from_io(e, path))
    }

    /// Deletes without following links: each folder is opened and emptied through that handle,
    /// so swapping a folder for a link during deletion can't delete anything outside it.
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios"
    ))]
    fn remove_tree(
        &self,
        path: &Path,
        step: &mut dyn FnMut(RemoveStep<'_>) -> FsResult<()>,
    ) -> FsResult<()> {
        crate::file_systems::remove_tree_at::remove_tree(path, step)
    }

    fn trash(&self, paths: &[PathBuf]) -> FsResult<()> {
        trash::delete_all(paths).map_err(|e| {
            let path = paths.first().map(PathBuf::as_path).unwrap_or(Path::new(""));
            FsError::new(FsErrorKind::Other, path, e.to_string())
        })
    }

    fn read_preview(&self, path: &Path, read: PreviewRead) -> FsResult<Vec<u8>> {
        // Checks first so only a regular file is opened (opening a pipe waits for a writer)
        let meta = fs::symlink_metadata(path).map_err(|e| FsError::from_io(e, path))?;
        if !meta.file_type().is_file() {
            return Err(FsError::not_regular_file(path));
        }
        read.check_size(meta.len(), path)?;
        // Checks what was opened, in case the path changed meanwhile
        let file = open_preview(path).map_err(|e| match e.raw_os_error() {
            #[cfg(unix)]
            Some(libc::ELOOP) => FsError::not_regular_file(path),
            _ => FsError::from_io(e, path),
        })?;
        let meta = file.metadata().map_err(|e| FsError::from_io(e, path))?;
        if !meta.file_type().is_file() {
            return Err(FsError::not_regular_file(path));
        }
        read.check_size(meta.len(), path)?;
        read.read(file, path)
    }
}

/// Opens a file to preview without following a link at `path` or blocking on a named pipe that appeared since the check.
#[cfg(unix)]
fn open_preview(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
}

#[cfg(not(unix))]
fn open_preview(path: &Path) -> io::Result<File> {
    File::open(path)
}

#[cfg(test)]
mod rename_fallback_tests {
    use super::rename_by_link;
    use std::{fs, io};

    #[test]
    fn failed_link_never_falls_back_to_replacing_a_competing_target() {
        for kind in [
            io::ErrorKind::Unsupported,
            io::ErrorKind::PermissionDenied,
            io::ErrorKind::CrossesDevices,
            io::ErrorKind::AlreadyExists,
        ] {
            let dir = tempfile::tempdir().unwrap();
            let from = dir.path().join("source");
            let to = dir.path().join("target");
            fs::write(&from, b"source").unwrap();

            let error = rename_by_link(
                &from,
                &to,
                |_, to| {
                    fs::write(to, b"competitor").unwrap();
                    Err(io::Error::from(kind))
                },
                |_| panic!("a failed link must never unlink the source"),
            )
            .unwrap_err();

            assert_eq!(error.kind(), kind);
            assert_eq!(fs::read(&from).unwrap(), b"source");
            assert_eq!(fs::read(&to).unwrap(), b"competitor");
        }
    }

    #[test]
    fn failed_source_unlink_does_not_remove_a_replacement_destination() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("source");
        let to = dir.path().join("target");
        fs::write(&from, b"source").unwrap();

        let error = rename_by_link(
            &from,
            &to,
            |from, to| fs::hard_link(from, to),
            |_| {
                fs::remove_file(&to).unwrap();
                fs::write(&to, b"competitor").unwrap();
                Err(io::ErrorKind::PermissionDenied.into())
            },
        )
        .unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert!(error.to_string().contains(&to.display().to_string()));
        assert_eq!(fs::read(&from).unwrap(), b"source");
        assert_eq!(fs::read(&to).unwrap(), b"competitor");
    }

    #[test]
    fn failed_source_unlink_keeps_the_linked_copy_and_reports_it() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("source");
        let to = dir.path().join("target");
        fs::write(&from, b"source").unwrap();

        let error = rename_by_link(
            &from,
            &to,
            |from, to| fs::hard_link(from, to),
            |_| Err(io::ErrorKind::PermissionDenied.into()),
        )
        .unwrap_err();

        assert_eq!(fs::read(&from).unwrap(), b"source");
        assert_eq!(fs::read(&to).unwrap(), b"source");
        assert!(error.to_string().contains(&to.display().to_string()));
    }
}
