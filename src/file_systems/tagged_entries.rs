use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::operations::FileSystem;
use crate::services::file_ops::plan::TransferSource;
use crate::services::operations::file_job::job::{Destination, FileJob};
use std::fmt::{Debug, Formatter, Result};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone)]
pub struct TaggedEntries {
    pub fs: Arc<dyn FileSystem>,
    pub entries: Vec<FileSystemEntry>,
}

impl TaggedEntries {
    pub fn new(
        fs: Arc<dyn FileSystem>,
        entries: impl IntoIterator<Item = FileSystemEntry>,
    ) -> Self {
        let mut entries: Vec<FileSystemEntry> = entries.into_iter().collect();
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Self { fs, entries }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns whether the items are on `fs`.
    pub fn is_on(&self, fs: &dyn FileSystem) -> bool {
        self.fs.id() == fs.id()
    }

    pub fn sources(&self) -> Vec<TransferSource> {
        self.entries
            .iter()
            .map(|entry| TransferSource {
                path: entry.path.clone(),
                // A link is moved and copied as a link, not as a folder
                is_dir: entry.is_real_dir(),
            })
            .collect()
    }

    pub fn paths(&self) -> Vec<PathBuf> {
        self.entries
            .iter()
            .map(|entry| entry.path.clone())
            .collect()
    }

    /// Returns a job copying the items into `folder` on `to`, which may be another file system.
    pub fn copy_into(&self, to: Arc<dyn FileSystem>, folder: PathBuf) -> FileJob {
        FileJob::Copy {
            from: self.fs.clone(),
            to,
            sources: self.sources(),
            destination: Destination::Into(folder),
        }
    }

    /// Returns a job moving the items into `folder` on their own file system.
    pub fn move_into(&self, folder: PathBuf) -> FileJob {
        FileJob::Move {
            fs: self.fs.clone(),
            sources: self.sources(),
            folder,
        }
    }

    /// Returns a job copying each item next to itself.
    pub fn duplicate(&self) -> FileJob {
        FileJob::Copy {
            from: self.fs.clone(),
            to: self.fs.clone(),
            sources: self.sources(),
            destination: Destination::Duplicate,
        }
    }

    /// Returns a job compressing the items into a new zip archive in `folder`.
    pub fn compress(&self, folder: PathBuf) -> FileJob {
        FileJob::Compress {
            fs: self.fs.clone(),
            paths: self.paths(),
            folder,
        }
    }

    /// Returns a job deleting the items for good.
    pub fn delete(&self) -> FileJob {
        FileJob::Delete {
            fs: self.fs.clone(),
            paths: self.paths(),
        }
    }
}

impl Debug for TaggedEntries {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        f.debug_struct("TaggedEntries")
            .field("fs", &self.fs.id())
            .field("entries", &self.entries)
            .finish()
    }
}
