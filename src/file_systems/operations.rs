use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::metadata::PathMetadata;
use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// A file being written by `FileSystem::create_writer`.
pub trait FileWriter: Write + Send {
    /// Flushes what was written to disk (fsync) before returning.
    /// Called before a cross-device copy is reported, and before a download or archive is put in place.
    fn sync(&mut self) -> std::io::Result<()>;
}

impl FileWriter for std::fs::File {
    fn sync(&mut self) -> std::io::Result<()> {
        self.flush()?;
        self.sync_all()
    }
}

impl FileWriter for Box<dyn FileWriter> {
    fn sync(&mut self) -> std::io::Result<()> {
        (**self).sync()
    }
}

/// What went wrong, independent of the file system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsErrorKind {
    NotFound,
    AlreadyExists,
    PermissionDenied,
    NotADirectory,
    IntoItself,
    InvalidName,
    CrossDevice,
    SourceRetained,
    Unsupported,
    Cancelled,
    Other,
}

/// An error from a file system operation, with the path it concerns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FsError {
    pub kind: FsErrorKind,
    pub path: PathBuf,
    pub message: String,
}

pub type FsResult<T> = Result<T, FsError>;

impl FsError {
    pub fn new(kind: FsErrorKind, path: &Path, message: impl Into<String>) -> Self {
        Self {
            kind,
            path: path.to_path_buf(),
            message: message.into(),
        }
    }

    pub fn from_io(error: std::io::Error, path: &Path) -> Self {
        use std::io::ErrorKind::*;
        let kind = match error.kind() {
            NotFound => FsErrorKind::NotFound,
            AlreadyExists => FsErrorKind::AlreadyExists,
            PermissionDenied => FsErrorKind::PermissionDenied,
            NotADirectory => FsErrorKind::NotADirectory,
            CrossesDevices => FsErrorKind::CrossDevice,
            InvalidInput | InvalidFilename => FsErrorKind::InvalidName,
            Unsupported => FsErrorKind::Unsupported,
            _ => FsErrorKind::Other,
        };
        Self::new(kind, path, error.to_string())
    }

    pub fn already_exists(path: &Path) -> Self {
        Self::new(FsErrorKind::AlreadyExists, path, "already exists")
    }

    pub fn cancelled(path: &Path) -> Self {
        Self::new(FsErrorKind::Cancelled, path, "cancelled")
    }

    /// Previews read only regular files (not links, pipes, devices or folders).
    pub fn not_regular_file(path: &Path) -> Self {
        Self::new(
            FsErrorKind::Unsupported,
            path,
            "not a regular file: no preview",
        )
    }

    /// A file too big to preview.
    pub fn too_large(path: &Path, max: u64) -> Self {
        Self::new(
            FsErrorKind::Unsupported,
            path,
            format!("larger than {max} bytes: no preview"),
        )
    }

    pub fn unsupported(path: &Path, what: &str) -> Self {
        Self::new(
            FsErrorKind::Unsupported,
            path,
            format!("{what} is not supported here"),
        )
    }
}

impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.message)
    }
}

impl std::error::Error for FsError {}

impl From<FsError> for String {
    fn from(error: FsError) -> Self {
        error.to_string()
    }
}

/// Identifies which file system an item is on, to tell copied or dragged items apart from their destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileSystemId {
    Local,
    Remote(Uuid),
}

/// Permissions for a copied file whose own aren't known.
pub const DEFAULT_FILE_MODE: u32 = 0o644;

/// Returns the permission bits a copy takes from its original: read, write and execute only.
/// Set-user-ID, set-group-ID and sticky are dropped, as `cp` (without `-p`) and Finder do, so a copy
/// never runs as another user. The umask then lowers these bits (see `FileSystem::create_writer`).
pub fn copied_mode(permissions: u32) -> u32 {
    permissions & 0o777
}

/// A step of `FileSystem::remove_tree`, for progress and cancelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoveStep<'a> {
    // About to remove this item (a folder: before its contents); an error returned here stops the removal
    Starting(&'a Path),
    Removed(&'a Path),
}

/// Largest image file a thumbnail or preview reads; decoding needs the whole file, so bigger ones are skipped.
/// 32 MiB holds any camera JPEG/HEIC and nearly any PNG, while bounding memory per preview.
pub const MAX_IMAGE_PREVIEW_BYTES: u64 = 32 * 1024 * 1024;

/// How much of a file a preview (thumbnail, text excerpt, Get Info) reads.
/// Previews only read regular files: links, named pipes, devices and folders are refused before opening,
/// so a `pic.png` linked to `/dev/zero` can't fill memory or block a worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewRead {
    Prefix(u64),
    Whole(u64),
}

impl PreviewRead {
    /// Refuses a file of `size` bytes before opening it, if it is too big.
    pub fn check_size(self, size: u64, path: &Path) -> FsResult<()> {
        match self {
            PreviewRead::Whole(max) if size > max => Err(FsError::too_large(path, max)),
            _ => Ok(()),
        }
    }

    /// Reads what this preview needs from an opened regular file.
    /// Stays bounded even if the file grows after the check: a file that turns out too large is refused.
    pub fn read(self, reader: impl Read, path: &Path) -> FsResult<Vec<u8>> {
        let limit = match self {
            PreviewRead::Prefix(max) => max,
            PreviewRead::Whole(max) => max.saturating_add(1),
        };
        let mut bytes = Vec::new();
        reader
            .take(limit)
            .read_to_end(&mut bytes)
            .map_err(|e| FsError::from_io(e, path))?;
        if let PreviewRead::Whole(max) = self {
            if bytes.len() as u64 > max {
                return Err(FsError::too_large(path, max));
            }
        }
        Ok(bytes)
    }
}

/// What a path is, without following symbolic links.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryType {
    File,
    Dir,
    Symlink,
}

/// A local or remote file system. Every implementation keeps one contract
/// (checked for local and SFTP by the conformance tests in `tests/common`):
///
/// - Symbolic links are never followed: listings and `metadata` describe a link itself,
///   with its target in `PathMetadata::link`. Only reading, writing and listing a path go through a link there.
/// - A missing path gives `None` from `metadata`, `entry_type` and `exists`; other operations on it fail with `NotFound`.
/// - Something not allowed fails with `PermissionDenied`.
/// - Nothing is ever replaced: creating, copying, renaming and linking fail with `AlreadyExists`
///   if anything (even a broken link) is at the destination. Local renames use exclusive rename or a
///   non-atomic hard-link fallback (see `rename_no_replace`); over SFTP the server is asked to check first,
///   which OpenSSH does atomically for files.
/// - What a file system can't do fails with `Unsupported`, never a panic.
pub trait FileSystem: Send + Sync {
    fn id(&self) -> FileSystemId;

    /// Lists the items in a folder (through a link, if `path` is one).
    fn list_dir(&self, path: &Path) -> FsResult<Vec<FileSystemEntry>>;

    /// Checks cheaply whether a folder has any entry, for folder artwork. Hidden items count;
    /// unknown backends may refuse, and errors must never be read as empty.
    fn directory_is_empty(&self, path: &Path) -> FsResult<bool> {
        Err(FsError::new(
            FsErrorKind::Unsupported,
            path,
            "folder icon probe unavailable",
        ))
    }

    /// Returns the metadata of the path without following a link there, or `None` if nothing is there.
    fn metadata(&self, path: &Path) -> FsResult<Option<PathMetadata>>;

    /// Captures metadata to preserve; called before reading contents, which can change access timestamps.
    fn capture_transfer_metadata(
        &self,
        path: &Path,
    ) -> FsResult<crate::file_systems::transfer_metadata::TransferMetadata> {
        let basic = self
            .metadata(path)?
            .ok_or_else(|| FsError::new(FsErrorKind::NotFound, path, "not found"))?;
        Ok(crate::file_systems::transfer_metadata::TransferMetadata { basic, local: None })
    }

    /// Applies preserved metadata after the contents (and, for directories, children).
    /// A strict move must fail rather than delete an original whose metadata was lost.
    fn apply_transfer_metadata(
        &self,
        path: &Path,
        _metadata: &crate::file_systems::transfer_metadata::TransferMetadata,
        strict: bool,
    ) -> FsResult<()> {
        if strict {
            Err(FsError::unsupported(path, "complete move metadata"))
        } else {
            Ok(())
        }
    }

    /// Returns what is at the path without following links, or `None` if nothing is there.
    fn entry_type(&self, path: &Path) -> FsResult<Option<EntryType>>;

    /// Returns whether anything (including a broken symbolic link) is at the path.
    fn exists(&self, path: &Path) -> FsResult<bool> {
        Ok(self.entry_type(path)?.is_some())
    }

    /// Resolves an existing path on this file system, following ancestor links.
    /// Used before transfers to reject destinations physically inside a source.
    fn canonicalize(&self, path: &Path) -> FsResult<PathBuf> {
        Err(FsError::unsupported(path, "resolving directory ancestry"))
    }

    /// Creates an empty file; fails if the path exists.
    fn create_file(&self, path: &Path) -> FsResult<()>;

    /// Creates a folder; fails if the path exists.
    fn create_dir(&self, path: &Path) -> FsResult<()>;

    /// Creates a directory for a copy with no access beyond `mode`, plus temporary owner access to fill it.
    /// Never replaces a path.
    fn create_copy_dir(&self, path: &Path, _mode: u32) -> FsResult<()> {
        Err(FsError::unsupported(path, "copying directory permissions"))
    }

    /// Applies the final permissions to a directory created by this job.
    fn finish_copy_dir(&self, path: &Path, _mode: u32) -> FsResult<()> {
        Err(FsError::unsupported(path, "copying directory permissions"))
    }

    /// Renames or moves within this file system; fails if `to` exists.
    /// Case-only renames depend on the file system's exclusive rename support.
    fn rename(&self, from: &Path, to: &Path) -> FsResult<()>;

    /// Reads a file from the start.
    fn open_reader(&self, path: &Path) -> FsResult<Box<dyn Read + Send>>;

    /// Creates a file to write; fails if the path exists. Only the read, write and execute bits of `mode`
    /// are used, lowered by the umask locally.
    fn create_writer(&self, path: &Path, mode: u32) -> FsResult<Box<dyn FileWriter>>;

    /// Returns the target of a symbolic link.
    fn read_link(&self, path: &Path) -> FsResult<PathBuf>;

    /// Creates a symbolic link at `link` pointing to `target`; fails if `link` exists.
    fn create_symlink(&self, target: &Path, link: &Path) -> FsResult<()>;

    /// Deletes a file or symbolic link.
    fn remove_file(&self, path: &Path) -> FsResult<()>;

    /// Deletes an empty folder.
    fn remove_dir(&self, path: &Path) -> FsResult<()>;

    /// Deletes a file, symbolic link (never its target) or folder tree, one item at a time, telling `step` about each.
    ///
    /// The default walks by path, so a folder swapped for a link mid-walk would be emptied through the link.
    /// The local file system overrides it with a walk that holds each folder open and never follows a link;
    /// SFTP has no such request, so this is the best the protocol allows.
    fn remove_tree(
        &self,
        path: &Path,
        step: &mut dyn FnMut(RemoveStep<'_>) -> FsResult<()>,
    ) -> FsResult<()> {
        step(RemoveStep::Starting(path))?;
        match self.entry_type(path)? {
            None => {}
            Some(EntryType::Dir) => {
                for child in self.list_dir(path)? {
                    self.remove_tree(&child.path, step)?;
                }
                self.remove_dir(path)?;
            }
            Some(_) => self.remove_file(path)?,
        }
        step(RemoveStep::Removed(path))
    }

    /// Moves items to the system trash where the file system has one (a link is trashed itself, never its target);
    /// fails with `Unsupported` where there is none.
    fn trash(&self, paths: &[PathBuf]) -> FsResult<()> {
        let path = paths.first().map(PathBuf::as_path).unwrap_or(Path::new(""));
        Err(FsError::unsupported(path, "Move to Trash"))
    }

    /// Reads what a preview needs of a file (see `PreviewRead`): only a regular file, never through a link,
    /// and never blocking on a named pipe or device.
    fn read_preview(&self, path: &Path, read: PreviewRead) -> FsResult<Vec<u8>>;

    fn is_local(&self) -> bool {
        self.id() == FileSystemId::Local
    }
}
