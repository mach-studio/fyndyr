use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::operations::FsResult;
use crate::services::operations::folder_stats::results::FolderStatsResults;
use crate::services::trash_restore::TrashDetails;

#[derive(Clone, Debug, Default)]
pub struct PathInfo {
    pub entry: FileSystemEntry,
    pub stats: FolderStatsResults,
    pub trash_details: Option<FsResult<TrashDetails>>,
}
