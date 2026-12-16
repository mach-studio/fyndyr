use crate::file_systems::executable::Executable;
use crate::utils::system_time_to_timestamp;
use std::fmt::Debug;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// What a symbolic link points to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    Dir,
    File,

    Missing,
}

/// Metadata of a file or directory.
/// Listings describe a symbolic link itself (its own size and dates), never its target.

#[derive(Clone, Debug, Default)]
pub struct PathMetadata {
    pub created: Option<i64>,
    pub modified: i64,
    pub accessed: i64,
    pub size: u64,
    pub permissions: u32,
    pub is_dir: bool,
    pub link: Option<LinkTarget>,
    /// Whether it is runnable (for a link, what it points to). Only local listings check; see `executable`.
    pub executable: Option<Executable>,
}

impl PathMetadata {
    /// Reads the metadata of a local item without following a link at `path`; only a link's target is also looked up.
    pub fn from_local(metadata: std::fs::Metadata, path: &Path) -> Self {
        let link = metadata
            .is_symlink()
            .then(|| match std::fs::metadata(path) {
                Ok(target) if target.is_dir() => LinkTarget::Dir,
                Ok(_) => LinkTarget::File,
                Err(_) => LinkTarget::Missing,
            });

        let mut modified = 0;
        let mut accessed = 0;

        if let Ok(m) = metadata.modified() {
            modified = system_time_to_timestamp(m);
        }
        if let Ok(a) = metadata.accessed() {
            accessed = system_time_to_timestamp(a);
        }

        Self {
            created: metadata.created().ok().map(system_time_to_timestamp),
            modified,
            accessed,
            size: metadata.len(),
            permissions: metadata.permissions().mode(),
            is_dir: metadata.is_dir(),
            link,
            executable: None,
        }
    }

    /// Builds metadata from a remote listing (which describes links themselves), with a link's target if it is one.
    pub fn from_remote(stat: ssh2::FileStat, link: Option<LinkTarget>) -> Self {
        Self {
            // SFTP (version 3) has no creation date
            created: None,
            modified: stat.mtime.unwrap_or_default() as i64,
            accessed: stat.atime.unwrap_or_default() as i64,
            size: stat.size.unwrap_or_default(),
            permissions: stat.perm.unwrap_or_default(),
            is_dir: stat.is_dir(),
            link,
            // Reading a remote file's start costs a round trip per file
            executable: None,
        }
    }

    /// Returns whether the file is read-only.
    pub fn is_readonly(&self) -> bool {
        (self.permissions & 0o200) == 0
    }
}
