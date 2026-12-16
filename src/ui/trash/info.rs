use crate::file_systems::entry::FileSystemEntry;
use crate::services::operations::folder_stats::results::FolderStatsResults;

#[derive(Clone, Debug, Default)]
pub struct TrashInfo {
    pub entry: FileSystemEntry,
    pub stats: FolderStatsResults,
}
