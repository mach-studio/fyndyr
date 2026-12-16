use crate::app::message::{JobMessage, Message};
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::tagged_entries::TaggedEntries;
use crate::services::file_ops::download_cache::{
    cached_download_folder, trim_download_cache_in_background,
};
use crate::services::file_ops::execute::TransferReport;
use crate::services::file_ops::progress::JobProgress;
use crate::services::operations::file_job::job::FileJob;
use crate::services::operations::file_job::operation::FileJobOperation;
use crate::services::operations::operation::Operation;
use crate::ui::jobs::state::{JobContext, JobKind};
use crate::ui::toast::state::ToastKind;
use iced::Task;
use std::path::Path;

/// Starts a job on `items` in the background.
pub fn start_job(
    kind: JobKind,
    items: &TaggedEntries,
    job: FileJob,
    folder: Option<&Path>,
    model: &mut Fyndyr,
) -> Task<Message> {
    if model.shutdown.is_active() {
        return Task::none();
    }
    if matches!(
        kind,
        JobKind::Paste
            | JobKind::Drop
            | JobKind::Move
            | JobKind::Duplicate
            | JobKind::Delete
            | JobKind::Compress
    ) && crate::message_handlers::trash::refuse_ordinary_action(model)
    {
        return Task::none();
    }
    let names: Vec<String> = items
        .entries
        .iter()
        .map(|entry| {
            entry
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect();
    let title = kind.title(&names, folder);
    tracing::info!("{title}");

    let context = JobContext {
        file_system: model.file_system.id(),
        folder: model.operation_folder().to_path_buf(),
        sidebar: model.selected_sidebar.clone(),
    };
    let (id, cancel) = model.jobs.start_in_context(kind, title, context);
    Task::sip(
        FileJobOperation { job, cancel }.into_sipper(),
        move |progress| Message::Job(JobMessage::Progress { id, progress }),
        move |report| Message::Job(JobMessage::Finished { id, report }),
    )
}

pub fn update_jobs(message: JobMessage, model: &mut Fyndyr) -> Task<Message> {
    match message {
        JobMessage::Progress { id, progress } => job_progress(id, progress, model),
        JobMessage::Finished { id, report } => job_finished(id, report, model),
        JobMessage::Cancel { id } => cancel_job(id, model),
    }
}

pub fn job_progress(id: u64, progress: JobProgress, model: &mut Fyndyr) -> Task<Message> {
    model.jobs.update(id, progress);
    Task::none()
}

pub fn cancel_job(id: u64, model: &mut Fyndyr) -> Task<Message> {
    if model.jobs.cancel(id) {
        tracing::info!("cancelling job {id}");
    }
    Task::none()
}

/// Opens a local file with its default application. The opener is detached, so one that waits
/// for its application to quit (some `xdg-open` setups) never holds up the window.
pub fn launch(path: &Path, model: &mut Fyndyr) {
    if let Err(error) = crate::services::trash_protection::TrashProtection::for_current_user()
        .check_target(&crate::file_systems::local::FileSystemLocal::new(), path)
    {
        model.toasts.error("Couldn't open", &error);
        return;
    }
    if let Err(e) = open::that_detached(path) {
        tracing::error!("Failed to launch file {:#?}: {:#?}", path, e);
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        model.toasts.push(
            ToastKind::Error,
            "Couldn't open",
            format!("No application could open \u{201c}{name}\u{201d}."),
        );
    }
}

/// Handles a finished job: shows errors, selects what a paste made, and refreshes the folder.
pub fn job_finished(id: u64, report: TransferReport, model: &mut Fyndyr) -> Task<Message> {
    let Some(job) = model.jobs.finish(id) else {
        return Task::none();
    };
    tracing::info!(
        "finished {:?}: {} done, {} failed{}",
        job.title,
        report.created.len(),
        report.errors.len(),
        if report.cancelled { ", cancelled" } else { "" }
    );
    let quitting = model.shutdown.is_active();
    model
        .toasts
        .errors(job.kind.failure_title(), &report.errors);
    if !report.errors.is_empty() {
        model.shutdown.keep_open();
    }
    if quitting && job.kind == JobKind::Open {
        // Doesn't open a downloaded file while quitting
        return Task::none();
    }

    let same_context = job.context.as_ref().is_some_and(|context| {
        context.file_system == model.file_system.id()
            && context.folder == model.operation_folder()
            && context.sidebar == model.selected_sidebar
    });

    // A downloaded file may still be opened after navigation; other jobs must not change another folder's state
    if job.kind != JobKind::Open && !same_context {
        return Task::none();
    }

    match job.kind {
        JobKind::Paste | JobKind::Compress if !report.created.is_empty() => {
            model.selected_entries = report
                .created
                .into_iter()
                .filter(|path| path.parent() == Some(model.operation_folder()))
                .map(|path| FileSystemEntry {
                    path,
                    metadata: None,
                })
                .collect();
        }

        JobKind::Move if !report.errors.is_empty() || report.cancelled => {
            // An incomplete move may keep its source, so keep the selection on the originals
        }
        JobKind::Duplicate | JobKind::Move | JobKind::Delete => model.selected_entries.clear(),
        JobKind::Open => {
            // Opens the downloaded copy, then trims the cache to its limit (never removing this copy)
            if let Some(local_path) = report.created.first() {
                launch(local_path, model);
                trim_download_cache_in_background(
                    model.settings.download_cache_max_bytes(),
                    cached_download_folder(local_path).into_iter().collect(),
                );
            }
            return Task::none();
        }
        _ => {}
    }

    crate::message_handlers::listing::refresh_operation_folder(model)
}
