use crate::file_systems::operations::{FileSystem, FsResult};
use crate::services::operations::folder_stats::results::FolderStatsResults;
use crate::services::operations::folder_stats::scanner::FolderStatsScanner;
use crate::services::operations::operation::Operation;
use iced::task::{sipper, Sipper};
use std::path::PathBuf;
use std::sync::Arc;

pub struct FolderStatsOperation {
    pub fs: Arc<dyn FileSystem>,
    pub path: PathBuf,
}

impl Operation for FolderStatsOperation {
    type Progress = FolderStatsResults;
    type Output = FsResult<FolderStatsResults>;

    fn into_sipper(self) -> impl Sipper<Self::Output, Self::Progress> {
        sipper(async move |mut sender| {
            let mut scanner = FolderStatsScanner::new(self.fs, self.path)?;

            while let Some(progress) = scanner.advance()? {
                sender.send(progress).await;
            }

            Ok(scanner.finish())
        })
    }
}
