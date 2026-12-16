use std::cmp::{max, min};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct FolderStatsResults {
    pub path: PathBuf,
    pub folders: u64,
    pub files: u64,
    pub total_size: u64,
    pub oldest_modified: i64,
    pub newest_modified: i64,
}

impl FolderStatsResults {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            oldest_modified: i64::MAX,
            newest_modified: 0,
            ..Default::default()
        }
    }

    pub fn update_modified(&mut self, modified: i64) {
        self.newest_modified = max(self.newest_modified, modified);
        self.oldest_modified = min(self.oldest_modified, modified);
    }
}
