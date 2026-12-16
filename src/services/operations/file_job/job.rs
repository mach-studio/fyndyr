use crate::file_systems::operations::{FileSystem, FsResult};
use crate::services::file_ops::compress::run_compress;
use crate::services::file_ops::execute::{run_delete, run_download, run_transfer, TransferReport};
use crate::services::file_ops::plan::{Transfer, TransferSource};
use crate::services::file_ops::progress::{CancelFlag, JobProgress};
use crate::services::trash_protection::TrashProtection;
use std::path::PathBuf;
use std::sync::Arc;

/// Where copied items go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    /// Into a folder on the target file system.
    Into(PathBuf),
    /// Next to each item, as "… copy".
    Duplicate,
}

pub enum FileJob {
    /// Copies items between file systems (or within one).
    Copy {
        from: Arc<dyn FileSystem>,
        to: Arc<dyn FileSystem>,
        sources: Vec<TransferSource>,
        destination: Destination,
    },
    /// Moves items into a folder on the same file system.
    Move {
        fs: Arc<dyn FileSystem>,
        sources: Vec<TransferSource>,
        folder: PathBuf,
    },
    /// Deletes items for good.
    Delete {
        fs: Arc<dyn FileSystem>,
        paths: Vec<PathBuf>,
    },
    /// Compresses items into a new zip archive in `folder`, on their file system.
    Compress {
        fs: Arc<dyn FileSystem>,
        paths: Vec<PathBuf>,
        folder: PathBuf,
    },
    /// Downloads a file to this computer, to open it.
    Download {
        from: Arc<dyn FileSystem>,
        path: PathBuf,
        /// The download cache containing `to`.
        cache: PathBuf,
        to: PathBuf,
    },
}

impl FileJob {
    /// Validates in the worker too, so menus, stale clipboard or drag payloads, direct messages and Favorites share one Trash policy.
    pub fn check_trash(&self, protection: &TrashProtection) -> FsResult<()> {
        match self {
            Self::Copy {
                from,
                to,
                sources,
                destination,
            } => match destination {
                Destination::Into(folder) => protection.check_target(to.as_ref(), folder),
                Destination::Duplicate => {
                    for source in sources {
                        protection.check_entry(from.as_ref(), &source.path)?;
                        if let Some(parent) = source.path.parent() {
                            protection.check_target(from.as_ref(), parent)?;
                        }
                    }
                    Ok(())
                }
            },
            Self::Move {
                fs,
                sources,
                folder,
            } => {
                protection.check_target(fs.as_ref(), folder)?;
                for source in sources {
                    protection.check_removal(fs.as_ref(), &source.path)?;
                }
                Ok(())
            }
            Self::Delete { fs, paths } => {
                for path in paths {
                    protection.check_removal(fs.as_ref(), path)?;
                }
                Ok(())
            }
            Self::Compress { fs, folder, .. } => protection.check_target(fs.as_ref(), folder),
            Self::Download { to, .. } => {
                protection.check_target(&crate::file_systems::local::FileSystemLocal::new(), to)
            }
        }
    }

    /// Runs the job on the calling thread.
    pub fn run(
        &self,
        cancel: &CancelFlag,
        on_progress: impl FnMut(&JobProgress),
    ) -> TransferReport {
        if let Err(error) = self.check_trash(&TrashProtection::for_current_user()) {
            return TransferReport::failed(error);
        }
        match self {
            FileJob::Copy {
                from,
                to,
                sources,
                destination,
            } => {
                let transfer = match destination {
                    Destination::Duplicate => Transfer::Duplicate,
                    Destination::Into(folder) if from.id() == to.id() => Transfer::CopyInto(folder),
                    Destination::Into(folder) => Transfer::CopyAcross(folder),
                };

                let to = if matches!(destination, Destination::Duplicate) {
                    from
                } else {
                    to
                };
                run_transfer(
                    from.as_ref(),
                    to.as_ref(),
                    sources,
                    transfer,
                    cancel,
                    on_progress,
                )
            }
            FileJob::Move {
                fs,
                sources,
                folder,
            } => run_transfer(
                fs.as_ref(),
                fs.as_ref(),
                sources,
                Transfer::MoveInto(folder),
                cancel,
                on_progress,
            ),
            FileJob::Delete { fs, paths } => run_delete(fs.as_ref(), paths, cancel, on_progress),
            FileJob::Compress { fs, paths, folder } => {
                run_compress(fs.as_ref(), paths, folder, cancel, on_progress)
            }
            FileJob::Download {
                from,
                path,
                cache,
                to,
            } => run_download(from.as_ref(), path, cache, to, cancel, on_progress),
        }
    }
}
