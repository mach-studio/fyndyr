//! Remote file system over SFTP.
//!
//! The SFTP handle is shared by listings, previews and jobs on their own threads, so its lock is held
//! only to send one request: files are opened under the lock, then read and written without it
//! (ssh2 serializes packets itself). A long copy never keeps a folder listing waiting.

use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::metadata::{LinkTarget, PathMetadata};
use crate::file_systems::operations::{
    copied_mode, EntryType, FileSystem, FileSystemId, FileWriter, FsError, FsErrorKind, FsResult,
    PreviewRead, DEFAULT_FILE_MODE,
};
use crate::hosts::remote_session::RemoteSession;
use ssh2::{ErrorCode, OpenFlags, OpenType, RenameFlags, Sftp};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::MutexGuard;

/// SFTP status codes (draft-ietf-secsh-filexfer).
const FX_NO_SUCH_FILE: i32 = 2;
const FX_PERMISSION_DENIED: i32 = 3;
const FX_OP_UNSUPPORTED: i32 = 8;
const FX_NO_SUCH_PATH: i32 = 10;
const FX_FILE_ALREADY_EXISTS: i32 = 11;
const FX_NOT_A_DIRECTORY: i32 = 19;
const FX_INVALID_FILENAME: i32 = 20;

// EXCLUSIVE only takes effect together with CREATE
const NEW_FILE: OpenFlags = OpenFlags::WRITE
    .union(OpenFlags::CREATE)
    .union(OpenFlags::EXCLUSIVE);

#[derive(Debug, Clone, PartialEq)]
pub struct FileSystemRemote {
    session: RemoteSession,
}

impl FileSystemRemote {
    pub fn new(session: RemoteSession) -> Self {
        Self { session }
    }

    fn sftp(&self, path: &Path) -> FsResult<MutexGuard<'_, Sftp>> {
        self.session
            .sftp
            .lock()
            .map_err(|e| FsError::new(FsErrorKind::Other, path, e.to_string()))
    }

    /// Returns what the symbolic link at `path` points to.
    fn link_target(&self, path: &Path) -> LinkTarget {
        match self.sftp(path).map(|sftp| sftp.stat(path)) {
            Ok(Ok(stat)) if stat.is_dir() => LinkTarget::Dir,
            Ok(Ok(_)) => LinkTarget::File,
            _ => LinkTarget::Missing,
        }
    }

    /// SFTP version 3 servers (OpenSSH) report an existing file as a generic failure, so checks first.
    fn create_error(&self, error: ssh2::Error, path: &Path) -> FsError {
        match self.exists(path) {
            Ok(true) => FsError::already_exists(path),
            _ => sftp_error(error, path),
        }
    }
}

fn sftp_error(error: ssh2::Error, path: &Path) -> FsError {
    let kind = match error.code() {
        ErrorCode::SFTP(FX_NO_SUCH_FILE | FX_NO_SUCH_PATH) => FsErrorKind::NotFound,
        ErrorCode::SFTP(FX_PERMISSION_DENIED) => FsErrorKind::PermissionDenied,
        ErrorCode::SFTP(FX_FILE_ALREADY_EXISTS) => FsErrorKind::AlreadyExists,
        ErrorCode::SFTP(FX_NOT_A_DIRECTORY) => FsErrorKind::NotADirectory,
        ErrorCode::SFTP(FX_INVALID_FILENAME) => FsErrorKind::InvalidName,
        ErrorCode::SFTP(FX_OP_UNSUPPORTED) => FsErrorKind::Unsupported,
        _ => FsErrorKind::Other,
    };
    FsError::new(kind, path, error.to_string())
}

/// Returns `Ok(None)` when nothing is at the path.
fn optional<T>(result: Result<T, ssh2::Error>, path: &Path) -> FsResult<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) => match sftp_error(e, path) {
            e if e.kind == FsErrorKind::NotFound => Ok(None),
            e => Err(e),
        },
    }
}

impl FileSystem for FileSystemRemote {
    fn id(&self) -> FileSystemId {
        FileSystemId::Remote(self.session.id)
    }

    fn directory_is_empty(&self, path: &Path) -> FsResult<bool> {
        let mut directory = self
            .sftp(path)?
            .opendir(path)
            .map_err(|e| sftp_error(e, path))?;
        loop {
            match directory.readdir() {
                Ok((name, _)) if name == Path::new(".") || name == Path::new("..") => continue,
                Ok(_) => return Ok(false),
                // ssh2's handle-level readdir reports end of directory as Session(-16).
                Err(error) if error.code() == ErrorCode::Session(-16) => return Ok(true),
                Err(error) => return Err(sftp_error(error, path)),
            }
        }
    }

    fn list_dir(&self, path: &Path) -> FsResult<Vec<FileSystemEntry>> {
        tracing::trace!("list_dir path: {}", path.display());

        let items = self.sftp(path)?.readdir(path).map_err(|e| {
            tracing::error!("Caught an error reading a directory: {:#?} {:#?}", path, e);
            sftp_error(e, path)
        })?;

        // Listings describe links themselves (OpenSSH lstats them), so only a link's target is requested
        Ok(items
            .into_iter()
            .map(|(path_buf, stat)| {
                let link = stat
                    .file_type()
                    .is_symlink()
                    .then(|| self.link_target(&path_buf));
                FileSystemEntry::from_remote(path_buf, stat, link)
            })
            .collect())
    }

    fn metadata(&self, path: &Path) -> FsResult<Option<PathMetadata>> {
        // The lock is released at the end of the statement, before `link_target`
        let stat = optional(self.sftp(path)?.lstat(path), path)?;
        Ok(stat.map(|stat| {
            let link = stat
                .file_type()
                .is_symlink()
                .then(|| self.link_target(path));
            PathMetadata::from_remote(stat, link)
        }))
    }

    fn apply_transfer_metadata(
        &self,
        path: &Path,
        metadata: &crate::file_systems::transfer_metadata::TransferMetadata,
        strict: bool,
    ) -> FsResult<()> {
        if strict {
            return Err(FsError::unsupported(
                path,
                "ownership, ACL and extended-attribute preservation over SFTP",
            ));
        }
        if metadata.basic.link.is_some() {
            // SFTP v3 SETSTAT follows links, so a link's target is never updated
            tracing::debug!(
                "SFTP cannot preserve link timestamps without following {}",
                path.display()
            );
            return Ok(());
        }
        let accessed = u32::try_from(metadata.basic.accessed).map_err(|_| {
            FsError::unsupported(path, "SFTP access time outside the protocol range")
        })?;
        let modified = u32::try_from(metadata.basic.modified).map_err(|_| {
            FsError::unsupported(path, "SFTP modification time outside the protocol range")
        })?;
        self.sftp(path)?
            .setstat(
                path,
                ssh2::FileStat {
                    size: None,
                    uid: None,
                    gid: None,
                    perm: None,
                    atime: Some(u64::from(accessed)),
                    mtime: Some(u64::from(modified)),
                },
            )
            .map_err(|e| sftp_error(e, path))
    }

    fn entry_type(&self, path: &Path) -> FsResult<Option<EntryType>> {
        Ok(optional(self.sftp(path)?.lstat(path), path)?.map(|stat| {
            let file_type = stat.file_type();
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
        self.sftp(path)?
            .realpath(path)
            .map_err(|e| sftp_error(e, path))
    }

    fn create_file(&self, path: &Path) -> FsResult<()> {
        tracing::debug!("path: {}", path.display());
        self.create_writer(path, DEFAULT_FILE_MODE).map(|_| ())
    }

    fn create_dir(&self, path: &Path) -> FsResult<()> {
        tracing::debug!("path: {}", path.display());
        // Servers report an existing folder as a generic failure: check first
        if self.exists(path)? {
            return Err(FsError::already_exists(path));
        }
        self.sftp(path)?
            .mkdir(path, 0o755)
            .map_err(|e| sftp_error(e, path))
    }

    fn create_copy_dir(&self, path: &Path, mode: u32) -> FsResult<()> {
        self.sftp(path)?
            .mkdir(path, (copied_mode(mode) | 0o700) as i32)
            .map_err(|e| sftp_error(e, path))
    }

    fn finish_copy_dir(&self, path: &Path, mode: u32) -> FsResult<()> {
        let sftp = self.sftp(path)?;
        let current = sftp.lstat(path).map_err(|e| sftp_error(e, path))?;
        sftp.setstat(
            path,
            ssh2::FileStat {
                size: None,
                uid: None,
                gid: None,
                atime: None,
                mtime: None,
                perm: Some(current.perm.unwrap_or(0o700) & copied_mode(mode)),
            },
        )
        .map_err(|e| sftp_error(e, path))
    }

    fn rename(&self, from: &Path, to: &Path) -> FsResult<()> {
        tracing::debug!("renaming: {}, to: {}", from.display(), to.display());
        if self.exists(to)? {
            return Err(FsError::already_exists(to));
        }
        // Without OVERWRITE the server refuses to replace an existing target
        self.sftp(from)?
            .rename(from, to, Some(RenameFlags::ATOMIC | RenameFlags::NATIVE))
            .map_err(|e| sftp_error(e, to))
    }

    fn open_reader(&self, path: &Path) -> FsResult<Box<dyn Read + Send>> {
        let file = self
            .sftp(path)?
            .open(path)
            .map_err(|e| sftp_error(e, path))?;
        Ok(Box::new(file))
    }

    fn create_writer(&self, path: &Path, mode: u32) -> FsResult<Box<dyn FileWriter>> {
        // The lock is released at the end of the statement, before `create_error`
        let result =
            self.sftp(path)?
                .open_mode(path, NEW_FILE, copied_mode(mode) as i32, OpenType::File);
        let file = result.map_err(|e| self.create_error(e, path))?;
        Ok(Box::new(file))
    }

    fn read_link(&self, path: &Path) -> FsResult<PathBuf> {
        self.sftp(path)?
            .readlink(path)
            .map_err(|e| sftp_error(e, path))
    }

    fn create_symlink(&self, target: &Path, link: &Path) -> FsResult<()> {
        tracing::debug!("link: {}, to: {}", link.display(), target.display());
        // Servers report an existing path as a generic failure: check first
        if self.exists(link)? {
            return Err(FsError::already_exists(link));
        }
        // OpenSSH's server takes SSH_FXP_SYMLINK's paths as (target, link), the reverse of the draft;
        // ssh2's `symlink(path, target)` sends them in that order. Checked by the SFTP conformance tests.
        self.sftp(link)?
            .symlink(target, link)
            .map_err(|e| sftp_error(e, link))
    }

    fn remove_file(&self, path: &Path) -> FsResult<()> {
        self.sftp(path)?
            .unlink(path)
            .map_err(|e| sftp_error(e, path))
    }

    fn remove_dir(&self, path: &Path) -> FsResult<()> {
        self.sftp(path)?
            .rmdir(path)
            .map_err(|e| sftp_error(e, path))
    }

    fn read_preview(&self, path: &Path, read: PreviewRead) -> FsResult<Vec<u8>> {
        // Checks first (lstat) so only a regular file is opened: the server would follow a link or could block on a pipe
        let stat = self
            .sftp(path)?
            .lstat(path)
            .map_err(|e| sftp_error(e, path))?;
        check_preview_stat(&stat, read, path)?;
        let mut file = self
            .sftp(path)?
            .open(path)
            .map_err(|e| sftp_error(e, path))?;
        // Checks what was opened, in case the path changed meanwhile
        let stat = file.stat().map_err(|e| sftp_error(e, path))?;
        check_preview_stat(&stat, read, path)?;
        read.read(file, path)
    }
}

/// Returns whether a remote file may be previewed: a regular file of a known size within the limit.
fn check_preview_stat(stat: &ssh2::FileStat, read: PreviewRead, path: &Path) -> FsResult<()> {
    if !stat.is_file() {
        return Err(FsError::not_regular_file(path));
    }
    // If the server doesn't report the size, the read itself is bounded
    read.check_size(stat.size.unwrap_or_default(), path)
}

/// Syncs a remote file with `fsync@openssh.com`. A server without it has already acknowledged every write,
/// which is as far as SFTP can go, so its "unsupported" isn't an error.
impl FileWriter for ssh2::File {
    fn sync(&mut self) -> std::io::Result<()> {
        self.flush()?;
        match self.fsync() {
            Ok(()) => Ok(()),
            Err(e) if e.code() == ErrorCode::SFTP(SFTP_OP_UNSUPPORTED) => {
                tracing::debug!("the server can't fsync: {e}");
                Ok(())
            }
            Err(e) => Err(std::io::Error::other(e)),
        }
    }
}

const SFTP_OP_UNSUPPORTED: i32 = 8;
