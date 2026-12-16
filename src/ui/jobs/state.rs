use crate::file_systems::operations::FileSystemId;
use crate::services::file_ops::progress::{CancelFlag, JobProgress};
use crate::ui::footer::format::items_text;
use crate::ui::sidebar::selection::SidebarSelection;
use crate::utils::{format_size, with_commas};
use std::path::{Path, PathBuf};

/// The browsing context that started a job, never inferred from its result paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobContext {
    pub file_system: FileSystemId,
    pub folder: PathBuf,
    pub sidebar: SidebarSelection,
}

/// What started a job; decides its title and what happens when it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobKind {
    Paste,
    /// Items dropped onto a folder.
    Drop,
    /// Items dragged into another folder on the same file system.
    Move,
    Duplicate,
    Delete,
    /// Items compressed into a zip archive.
    Compress,
    /// A remote file downloaded to be opened.
    Open,
}

impl JobKind {
    /// Returns "Copying “a.txt” to “Target”", "Duplicating 3 items", ...
    pub fn title(self, names: &[String], folder: Option<&Path>) -> String {
        let what = match names {
            [name] => quoted(name),
            _ => format!("{} items", with_commas(names.len() as u64)),
        };
        let folder = folder
            .and_then(Path::file_name)
            .map(|name| quoted(&name.to_string_lossy()));
        match (self, folder) {
            (JobKind::Paste | JobKind::Drop, Some(folder)) => format!("Copying {what} to {folder}"),
            (JobKind::Paste | JobKind::Drop, None) => format!("Copying {what}"),
            (JobKind::Move, Some(folder)) => format!("Moving {what} to {folder}"),
            (JobKind::Move, None) => format!("Moving {what}"),
            (JobKind::Duplicate, _) => format!("Duplicating {what}"),
            (JobKind::Delete, _) => format!("Deleting {what}"),
            (JobKind::Compress, _) => format!("Compressing {what}"),
            (JobKind::Open, _) => format!("Downloading {what}"),
        }
    }

    /// Returns the heading of an error toast.
    pub fn failure_title(self) -> &'static str {
        match self {
            JobKind::Paste => "Couldn't paste",
            JobKind::Drop => "Couldn't copy",
            JobKind::Move => "Couldn't move",
            JobKind::Duplicate => "Couldn't duplicate",
            JobKind::Delete => "Couldn't delete",
            JobKind::Compress => "Couldn't compress",
            JobKind::Open => "Couldn't open",
        }
    }
}

fn quoted(name: &str) -> String {
    format!("\u{201c}{name}\u{201d}")
}

/// Returns "Preparing…", "12.50 MB of 300.00 MB", "3 of 10 items".
pub fn progress_text(progress: &JobProgress) -> String {
    if progress.preparing {
        "Preparing\u{2026}".to_string()
    } else if progress.bytes_total > 0 {
        format!(
            "{} of {}",
            format_size(progress.bytes_done),
            format_size(progress.bytes_total)
        )
    } else {
        format!(
            "{} of {}",
            with_commas(progress.items_done),
            items_text(progress.items_total as usize)
        )
    }
}

#[derive(Debug)]
pub struct RunningJob {
    pub id: u64,
    pub kind: JobKind,
    pub title: String,
    pub progress: JobProgress,
    pub cancel: CancelFlag,
    pub context: Option<JobContext>,
}

impl RunningJob {
    /// Cancel was pressed; the job stops at its next check.
    pub fn is_cancelling(&self) -> bool {
        self.cancel.is_cancelled()
    }
}

#[derive(Debug, Default)]
pub struct Jobs {
    items: Vec<RunningJob>,
    next_id: u64,
}

impl Jobs {
    /// Returns the jobs, oldest first.
    pub fn items(&self) -> &[RunningJob] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Tracks a new job; returns its id and the flag that cancels it.
    pub fn start(&mut self, kind: JobKind, title: String) -> (u64, CancelFlag) {
        let id = self.next_id;
        self.next_id += 1;
        let cancel = CancelFlag::new();
        self.items.push(RunningJob {
            id,
            kind,
            title,
            progress: JobProgress {
                preparing: true,
                ..Default::default()
            },
            cancel: cancel.clone(),
            context: None,
        });
        (id, cancel)
    }

    /// Starts a job whose completion may only update this browsing context.
    pub fn start_in_context(
        &mut self,
        kind: JobKind,
        title: String,
        context: JobContext,
    ) -> (u64, CancelFlag) {
        let (id, cancel) = self.start(kind, title);
        if let Some(job) = self.items.iter_mut().find(|job| job.id == id) {
            job.context = Some(context);
        }
        (id, cancel)
    }

    pub fn update(&mut self, id: u64, progress: JobProgress) {
        if let Some(job) = self.items.iter_mut().find(|job| job.id == id) {
            job.progress = progress;
        }
    }

    /// Asks a job to stop. Returns false if it already ended.
    pub fn cancel(&self, id: u64) -> bool {
        match self.items.iter().find(|job| job.id == id) {
            Some(job) => {
                job.cancel.cancel();
                true
            }
            None => false,
        }
    }

    /// Stops tracking a job that ended.
    pub fn finish(&mut self, id: u64) -> Option<RunningJob> {
        let index = self.items.iter().position(|job| job.id == id)?;
        Some(self.items.remove(index))
    }
}
