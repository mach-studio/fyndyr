use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::operations::{FileSystem, FsResult};
use crate::services::operations::folder_stats::results::FolderStatsResults;
use std::path::PathBuf;
use std::sync::Arc;
use std::vec::IntoIter;

pub struct FolderStatsScanner {
    fs: Arc<dyn FileSystem>,
    pending: Vec<PendingDir>,
    processed: u64,
    results: FolderStatsResults,
}

struct PendingDir {
    entries: IntoIter<FileSystemEntry>,
}

impl FolderStatsScanner {
    pub fn new(fs: Arc<dyn FileSystem>, root: PathBuf) -> FsResult<Self> {
        tracing::trace!("scanning path: {}", root.display());
        let entries = fs.list_dir(&root)?;
        Ok(Self {
            fs,
            pending: vec![PendingDir {
                entries: entries.into_iter(),
            }],
            processed: 0,
            results: FolderStatsResults::new(root),
        })
    }

    pub fn advance(&mut self) -> FsResult<Option<FolderStatsResults>> {
        while let Some(dir) = self.pending.last_mut() {
            let Some(entry) = dir.entries.next() else {
                self.pending.pop();
                continue;
            };

            self.processed += 1;

            // A link, even to a folder, counts as one small item, as Finder counts an alias
            if entry.is_real_dir() {
                self.results.folders += 1;
                match self.fs.list_dir(&entry.path) {
                    Ok(entries) => {
                        self.pending.push(PendingDir {
                            entries: entries.into_iter(),
                        });
                    }
                    Err(error) => {
                        tracing::warn!(
                            "Unable to scan {:?} due to {:#?}",
                            entry.path.display(),
                            error
                        );
                    }
                }
            } else {
                self.results.files += 1;
                if let Some(metadata) = entry.metadata.as_ref() {
                    self.results.total_size += metadata.size;
                }
            }

            if let Some(metadata) = entry.metadata.as_ref() {
                self.results.update_modified(metadata.modified);
            }

            if self.processed.is_multiple_of(1000) {
                return Ok(Some(self.results.clone()));
            }
        }
        Ok(None)
    }

    pub fn finish(self) -> FolderStatsResults {
        tracing::trace!("finished gathering folder stats: {:?}", self.results);
        self.results
    }
}
