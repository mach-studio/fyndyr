//! Small file system mutations run on worker threads; completion is scoped to the browsing context that requested them.
use crate::app::message::Message;
use crate::app::model::{Fyndyr, PendingRename};
use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::operations::{FsError, FsErrorKind, FsResult};
use crate::message_handlers::entry::{follow_renamed_item, reload_after_rename};
use crate::message_handlers::listing::refresh_operation_folder;
use crate::services::background::on_thread;
use crate::ui::jobs::state::JobContext;
use iced::Task;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub enum MutationResult {
    Restored {
        paths: Vec<PathBuf>,
        errors: Vec<FsError>,
        is_empty: bool,
    },
    Created(PathBuf),
    Renamed {
        old: PathBuf,
        new: PathBuf,
    },
    Trashed,
    EmptiedTrash {
        is_empty: bool,
    },
    Unchanged,
}

pub fn run_mutation(
    title: &'static str,
    model: &mut Fyndyr,
    work: impl FnOnce() -> FsResult<MutationResult> + Send + 'static,
) -> Task<Message> {
    let Some(id) = model.shutdown.start_mutation() else {
        return Task::none();
    };
    let context = JobContext {
        file_system: model.file_system.id(),
        folder: model.operation_folder().to_path_buf(),
        sidebar: model.selected_sidebar.clone(),
    };

    Task::perform(
        async move {
            let result = on_thread(work).await.unwrap_or_else(|| {
                Err(FsError::new(
                    FsErrorKind::Other,
                    Path::new(""),
                    "the operation stopped unexpectedly",
                ))
            });
            (context, result)
        },
        move |(context, result)| Message::MutationFinished {
            id,
            title,
            context,
            result,
        },
    )
}

pub fn mutation_finished(
    id: u64,
    title: &'static str,
    context: JobContext,
    result: FsResult<MutationResult>,
    model: &mut Fyndyr,
) -> Task<Message> {
    if !model.shutdown.finish_mutation(id) {
        return Task::none();
    }
    let same = context.file_system == model.file_system.id()
        && context.folder == model.operation_folder()
        && context.sidebar == model.selected_sidebar;
    let outcome = match result {
        Ok(outcome) => outcome,
        Err(error) => {
            model.shutdown.keep_open();
            model.toasts.error(title, &error);
            let listing = if same {
                refresh_operation_folder(model)
            } else {
                Task::none()
            };
            let search = crate::message_handlers::search::refresh_trash_search(model);
            return Task::batch([listing, search]);
        }
    };
    // The sidebar's Trash indicator reflects local state, regardless of navigation
    match &outcome {
        MutationResult::Trashed => model.trash_is_empty = false,
        MutationResult::EmptiedTrash { is_empty } => model.trash_is_empty = *is_empty,
        MutationResult::Restored {
            errors, is_empty, ..
        } => {
            model.trash_is_empty = *is_empty;
            if !errors.is_empty() {
                model.shutdown.keep_open();
                model
                    .toasts
                    .errors("Some items could not be restored", errors);
            }
        }
        _ => {}
    }
    let changed_trash = matches!(
        &outcome,
        MutationResult::Trashed
            | MutationResult::Restored { .. }
            | MutationResult::EmptiedTrash { .. }
    );
    if !same {
        return if changed_trash {
            crate::message_handlers::search::refresh_trash_search(model)
        } else {
            Task::none()
        };
    }
    // Captured before the refresh, which decides between a folder and a column load
    let created = if let MutationResult::Created(path) = &outcome {
        let column = model.operation_folder() != model.active_entry.path;
        Some((path.clone(), column))
    } else {
        None
    };
    match outcome {
        MutationResult::Created(path) => {
            let entry = FileSystemEntry::new(path, None);
            model.selected_entries.clear();
            model.selected_entries.insert(entry.clone());
            model.anchor_entry = Some(entry);
        }
        MutationResult::Renamed { old, new } => {
            follow_renamed_item(&old, &new, model);
            return reload_after_rename(&new, model);
        }
        MutationResult::Trashed => {
            model.selected_entries.clear();
            model.anchor_entry = None;
        }
        MutationResult::Restored { paths, errors, .. } => {
            model
                .selected_entries
                .retain(|entry| !paths.contains(&entry.path));
            if model
                .anchor_entry
                .as_ref()
                .is_some_and(|entry| paths.contains(&entry.path))
            {
                model.anchor_entry = None;
            }
            // Also drops details of an item moved before a cleanup failure, leaving unrelated Get Info overlays alone
            let close_info = match &model.info_overlay {
                Some(crate::ui::info::overlay::InfoOverlay::Path(info)) => {
                    paths.contains(&info.entry.path)
                        || errors.iter().any(|error| error.path == info.entry.path)
                }
                _ => false,
            };
            if close_info {
                model.clear_info_overlays();
            }
        }
        MutationResult::Unchanged => return Task::none(),
        MutationResult::EmptiedTrash { .. } => {}
    }
    let listing = refresh_operation_folder(model);
    // Records the pending rename against the listing generation the refresh started; the name is edited when it arrives
    if let Some((path, column)) = created {
        model.pending_rename = Some(PendingRename {
            generation: if column {
                model.column_load.current()
            } else {
                model.folder_load.current()
            },
            path,
            column,
        });
    }
    if changed_trash {
        Task::batch([
            listing,
            crate::message_handlers::search::refresh_trash_search(model),
        ])
    } else {
        listing
    }
}
