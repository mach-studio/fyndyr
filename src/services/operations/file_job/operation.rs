use crate::file_systems::operations::{FsError, FsErrorKind};
use crate::services::file_ops::execute::TransferReport;
use crate::services::file_ops::progress::{CancelFlag, JobProgress};
use crate::services::operations::file_job::job::FileJob;
use crate::services::operations::operation::Operation;
use futures::channel::{mpsc, oneshot};
use futures::StreamExt;
use iced::task::{sipper, Sipper};
use std::path::Path;
use std::time::{Duration, Instant};

/// Minimum interval between redraws for one job.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

pub struct FileJobOperation {
    pub job: FileJob,
    pub cancel: CancelFlag,
}

impl Operation for FileJobOperation {
    type Progress = JobProgress;
    type Output = TransferReport;

    fn into_sipper(self) -> impl Sipper<Self::Output, Self::Progress> {
        sipper(async move |mut sender| {
            let (progress_tx, mut progress_rx) = mpsc::unbounded();
            let (done_tx, done_rx) = oneshot::channel();

            std::thread::spawn(move || {
                let mut last_sent: Option<Instant> = None;
                let report = self.job.run(&self.cancel, |progress| {
                    if last_sent.is_none_or(|sent| sent.elapsed() >= PROGRESS_INTERVAL) {
                        last_sent = Some(Instant::now());
                        let _ = progress_tx.unbounded_send(progress.clone());
                    }
                });

                drop(progress_tx);
                let _ = done_tx.send(report);
            });

            while let Some(progress) = progress_rx.next().await {
                sender.send(progress).await;
            }
            done_rx.await.unwrap_or_else(|_| {
                TransferReport::failed(FsError::new(
                    FsErrorKind::Other,
                    Path::new(""),
                    "the operation stopped unexpectedly",
                ))
            })
        })
    }
}
