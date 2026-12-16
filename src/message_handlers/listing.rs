use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::operations::{FileSystem, FsError, FsErrorKind, FsResult};
use crate::message_handlers::cache::{load_image_cache, load_search_previews, load_text_cache};
use crate::message_handlers::shared::load_available_space;
use crate::services::background::on_thread;
use crate::services::listing::{
    drop_collapsed_children, folder_is_gone, is_at_or_under, list_existing_folder, list_tree,
    parent_folder, retain_listed_expansions,
};
use crate::ui::path::column::directory_column::{column_width_at, DirectoryColumn};
use crate::ui::path::path_type::PathType;
use crate::ui::sidebar::selection::SidebarSelection;
use crate::ui::table::rows::ScrollWindow;
use crate::utils::get_os_trash;
use iced::widget::operation;
use iced::widget::operation::scrollable::RelativeOffset;
use iced::widget::operation::Animation;
use iced::Task;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Lists the current folder (and its expanded folders) again, in the background.
pub fn refresh_directory(model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("refreshing directory: {:?}", model.active_entry);

    model.pending_rename = None;

    let path = model.active_entry.path.clone();
    model
        .folder_emptiness
        .remove(&(model.file_system.id(), path.clone()));
    let generation = model.folder_load.advance();
    model.is_loading_folder = true;
    let expanded = model.expanded_entries.clone();
    // Keeps old items while the same folder reloads, but never shows another folder's items.
    // A newly opened folder starts at the top.
    let mut scroll_to_top = Task::none();
    if model.listed_folder.as_ref() == Some(&path) {
        drop_collapsed_children(&mut model.file_system_entries, &path, &expanded);
    } else {
        model.file_system_entries.clear();
        model.listed_folder = None;
        model.list_scroll = ScrollWindow::default();
        model.icon_scroll = ScrollWindow::default();
        model.column_strip = Default::default();
        scroll_to_top = Task::batch([
            operation::scrollable::snap_to(
                model.list_id.clone(),
                RelativeOffset::START,
                Animation::Instant,
            ),
            operation::scrollable::snap_to(
                model.icon_id.clone(),
                RelativeOffset::START,
                Animation::Instant,
            ),
        ]);
        scroll_to_top = scroll_to_top.chain(operation::scrollable::snap_to(
            model.column_strip.id.clone(),
            RelativeOffset::START,
            Animation::Instant,
        ));
    }

    let sort = model.sort_entry_state;
    // If this folder or an ancestor is gone, lists the nearest remaining ancestor
    list_in_background(model.file_system.clone(), path, move |fs, path| {
        list_existing_folder(fs, &path, &expanded, &sort)
    })
    .map(move |(path, result)| Message::FolderListed {
        generation,
        path,
        result,
    })
    .chain(scroll_to_top)
}

/// Lists a folder opened in column view, in the background.
pub fn load_column(path: PathBuf, model: &mut Fyndyr) -> Task<Message> {
    model.pending_rename = None;
    model
        .folder_emptiness
        .remove(&(model.file_system.id(), path.clone()));
    let generation = model.column_load.advance();
    let sort = model.sort_entry_state;
    list_in_background(model.file_system.clone(), path, move |fs, path| {
        let result = list_tree(fs, &path, &HashSet::new(), &sort);
        (path, result)
    })
    .map(move |(path, result)| Message::ColumnListed {
        generation,
        path,
        result,
    })
}

fn list_in_background(
    fs: Arc<dyn FileSystem>,
    path: PathBuf,
    list: impl FnOnce(&dyn FileSystem, PathBuf) -> (PathBuf, FsResult<Vec<FileSystemEntry>>)
        + Send
        + 'static,
) -> Task<(PathBuf, FsResult<Vec<FileSystemEntry>>)> {
    Task::perform(on_thread(move || list(fs.as_ref(), path)), |answer| {
        answer.unwrap_or_else(|| {
            let error = FsError::new(
                FsErrorKind::Other,
                Path::new(""),
                "the listing stopped unexpectedly",
            );
            (PathBuf::new(), Err(error))
        })
    })
}

pub fn folder_listed(
    generation: u64,
    path: PathBuf,
    result: FsResult<Vec<FileSystemEntry>>,
    model: &mut Fyndyr,
) -> Task<Message> {
    if !model.folder_load.is_current(generation) {
        tracing::debug!("ignoring an outdated listing of {}", path.display());
        return Task::none();
    }
    model.is_loading_folder = false;

    let entries = match result {
        Ok(entries) => entries,
        Err(e) => {
            model.file_system_entries.clear();
            model.available_space = None;
            model.toasts.error("Couldn't open the folder", &e);
            return Task::none();
        }
    };

    if path != model.active_entry.path {
        adopt_surviving_folder(&path, model);
    }
    model.listed_folder = Some(path.clone());

    model.remember_folder_contents(&path, &entries);

    if path == get_os_trash() {
        model.trash_is_empty = entries.is_empty();
    }
    retain_listed_expansions(&mut model.expanded_entries, &path, &entries);
    model.image_cache.clear();

    model.search.previews_requested.clear();
    model.image_previews_requested.clear();
    model.image_previews_failed.clear();
    model.file_system_entries = entries;

    let children: Vec<FileSystemEntry> = model
        .file_system_entries
        .iter()
        .filter(|entry| entry.path.parent() == Some(path.as_path()))
        .cloned()
        .collect();
    let new_column = !model
        .directory_columns
        .iter()
        .any(|column| column.path == path);
    if let Some(column) = model.directory_columns.iter_mut().find(|c| c.path == path) {
        column.entries = children.clone();
    } else {
        let width = column_width_at(&model.column_view_widths, model.directory_columns.len());
        model.directory_columns.push(DirectoryColumn {
            path: path.clone(),
            entries: children.clone(),
            width,
            ..Default::default()
        });
    }
    // Selects the first visible item when column view opens, like Finder, so arrows have a cursor
    let select_initial = model.path_type == PathType::Column
        && !model.search.is_active()
        && model.selected_entries.is_empty();
    if select_initial {
        if let Some(first) = children.iter().find(|e| {
            (model.settings.show_hidden_files || !e.is_hidden())
                && (model.settings.show_readonly_files || !e.is_readonly())
        }) {
            if let Some(column) = model.directory_columns.iter_mut().find(|c| c.path == path) {
                column.selected = Some(first.path.clone());
            }
            model.selected_entries.insert(first.clone());
            model.anchor_entry = Some(first.clone());
        }
    }

    let rename =
        crate::message_handlers::entry::start_listed_rename(false, generation, &path, model);
    Task::batch(vec![
        load_text_cache(model),
        load_image_cache(model),
        load_search_previews(model),
        load_available_space(model),
        crate::message_handlers::columns::sync_preview(model),
        if select_initial || new_column {
            crate::message_handlers::columns::reveal_selection(model)
        } else {
            Task::none()
        },
        rename,
    ])
}

pub fn column_listed(
    generation: u64,
    path: PathBuf,
    result: FsResult<Vec<FileSystemEntry>>,
    model: &mut Fyndyr,
) -> Task<Message> {
    if !model.column_load.is_current(generation) {
        tracing::debug!("ignoring an outdated column listing of {}", path.display());
        return Task::none();
    }
    if !model.directory_columns.iter().any(|c| c.path == path) {
        return Task::none();
    }
    match result {
        Ok(entries) => {
            let first_visible = entries
                .iter()
                .find(|entry| {
                    (model.settings.show_hidden_files || !entry.is_hidden())
                        && (model.settings.show_readonly_files || !entry.is_readonly())
                })
                .cloned();
            model.remember_folder_contents(&path, &entries);
            let select_first =
                !model.search.is_active() && model.select_first_column.as_ref() == Some(&path);
            if select_first {
                model.select_first_column = None;
            }
            if let Some(column) = model.directory_columns.iter_mut().rfind(|c| c.path == path) {
                column.entries = entries.clone();
                if select_first {
                    if let Some(first) = first_visible.as_ref() {
                        column.selected = Some(first.path.clone());
                    }
                }
            }
            if select_first {
                if let Some(first) = first_visible.as_ref() {
                    model.selected_entries.clear();
                    model.selected_entries.insert(first.clone());
                    model.anchor_entry = Some(first.clone());
                }
            }
            model.file_system_entries = entries;
            let preview = if select_first {
                model
                    .anchor_entry
                    .clone()
                    .map(|entry| crate::message_handlers::columns::follow_preview(&entry, model))
                    .unwrap_or_else(Task::none)
            } else {
                Task::none()
            };
            let rename =
                crate::message_handlers::entry::start_listed_rename(true, generation, &path, model);
            Task::batch([
                load_image_cache(model),
                preview,
                if select_first {
                    crate::message_handlers::columns::reveal_selection(model)
                } else {
                    Task::none()
                },
                rename,
            ])
        }
        Err(e) if folder_is_gone(e.kind) => {
            let was = model.active_entry.path.clone();
            drop_missing_columns(&path, model);

            if model.active_entry.path != was {
                refresh_directory(model)
            } else {
                Task::none()
            }
        }
        Err(e) => {
            model.toasts.error("Couldn't open the folder", &e);
            Task::none()
        }
    }
}

/// Refreshes the folder targeted by Paste or New File, keeping its parent columns.
pub fn refresh_operation_folder(model: &mut Fyndyr) -> Task<Message> {
    let folder = model.operation_folder().to_path_buf();
    if folder != model.active_entry.path {
        load_column(folder, model)
    } else {
        refresh_directory(model)
    }
}

/// Moves from a folder that is gone to `surviving`, its nearest existing ancestor, dropping stale columns and selection.
/// The sidebar keeps a favorite containing the path, or follows the nearest one that does.
fn adopt_surviving_folder(surviving: &Path, model: &mut Fyndyr) {
    if surviving == model.active_entry.path {
        return;
    }

    if !is_at_or_under(&model.active_entry.path, surviving)
        && !model
            .directory_columns
            .iter()
            .any(|column| is_at_or_under(&column.path, surviving))
    {
        return;
    }
    drop_columns_below(surviving, model);
    model.active_entry = FileSystemEntry::new(surviving.to_path_buf(), None);
    model.preview_column = None;
    model.selected_entries.clear();
    model.anchor_entry = None;
    model.rename_state = None;
    if model.search.is_active() {
        model.search.close();
    }
    retarget_favorite(surviving, model);
    if let Some(parent) = surviving.parent() {
        if let Some(column) = model
            .directory_columns
            .iter_mut()
            .find(|column| column.path == parent)
        {
            column.selected = Some(surviving.to_path_buf());
        }
    }
}

/// Handles a missing column folder: drops it and the columns to its right, and clears a selection of it.
/// If the open folder was inside it, moves up to the surviving parent.
fn drop_missing_columns(missing: &Path, model: &mut Fyndyr) {
    let surviving = parent_folder(missing);
    model
        .directory_columns
        .retain(|column| !is_at_or_under(&column.path, missing));
    for column in &mut model.directory_columns {
        if column
            .selected
            .as_ref()
            .is_some_and(|path| is_at_or_under(path, missing))
        {
            column.selected = None;
        }
        column
            .entries
            .retain(|entry| !is_at_or_under(&entry.path, missing));
    }
    if let Some(preview) = &model.preview_column {
        if is_at_or_under(&preview.path, missing) {
            model.preview_column = None;
        }
    }
    model
        .selected_entries
        .retain(|entry| !is_at_or_under(&entry.path, missing));
    if model
        .anchor_entry
        .as_ref()
        .is_some_and(|entry| is_at_or_under(&entry.path, missing))
    {
        model.anchor_entry = None;
    }
    if let Some(surviving) = surviving.as_ref() {
        if let Some(parent) = surviving.parent() {
            if let Some(column) = model
                .directory_columns
                .iter_mut()
                .find(|column| column.path == parent)
            {
                column.selected = Some(surviving.clone());
            }
        }
    }
    if is_at_or_under(&model.active_entry.path, missing) {
        let next = surviving.unwrap_or_else(|| missing.to_path_buf());
        adopt_surviving_folder(&next, model);
    }
}

fn drop_columns_below(surviving: &Path, model: &mut Fyndyr) {
    model
        .directory_columns
        .retain(|column| column.path == surviving || is_at_or_under(surviving, &column.path));
}

fn retarget_favorite(path: &Path, model: &mut Fyndyr) {
    let SidebarSelection::Favorite(current) = model.selected_sidebar else {
        return;
    };
    let still_covers = model
        .favorites
        .get(current)
        .is_some_and(|favorite| is_at_or_under(path, &favorite.entry.path));
    if still_covers {
        return;
    }
    let best = model
        .favorites
        .iter()
        .enumerate()
        .filter(|(_, favorite)| is_at_or_under(path, &favorite.entry.path))
        .max_by_key(|(_, favorite)| favorite.entry.path.as_os_str().len());
    if let Some((index, _)) = best {
        model.selected_sidebar = SidebarSelection::Favorite(index);
    }
}
