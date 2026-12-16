use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::kind::Kind;
use crate::file_systems::tagged_entries::TaggedEntries;
use crate::message_handlers::drop::{drop_into, entry_drop_folder};
use crate::message_handlers::jobs::{launch, start_job};
use crate::message_handlers::listing::{load_column, refresh_directory};
use crate::message_handlers::search::follow_search_preview;
use crate::message_handlers::shared::get_image_handle;
use crate::services::drag_and_drop::payload::DragPayload;
use crate::services::drag_and_drop::rules::{press_selection, PressSelection};
use crate::services::drag_and_drop::shared::drag_pressed;
use crate::services::drag_and_drop::state::DragState;
use crate::services::file_ops::compress::archive_folder;
use crate::services::file_ops::download_cache::{download_cache_path, download_cache_root};
use crate::services::file_ops::execute::{create_untitled, rename_item};
use crate::services::file_ops::names::rename_selection_len;
use crate::services::operations::file_job::job::FileJob;
use crate::services::persistence::cache::kind::CacheKind;
use crate::services::persistence::cache::load::CacheLoad;
use crate::services::persistence::sidebar::save_favorites;
use crate::services::rename_state::{RenameState, RENAME_FIELD_ID};
use crate::services::rename_target::{follow_rename, RenameTarget};
use crate::services::sort::apply::sort_file_system_entries;
use crate::ui::jobs::state::JobKind;
use crate::ui::path::column::directory_column::{column_width_at, DirectoryColumn};
use crate::ui::path::column::resize_state::ColumnResizeState;
use crate::ui::path::list::sort_column::EntriesSortColumn;
use crate::ui::path::path_type::PathType;
use crate::ui::search::results::shown_items;
use crate::ui::toast::state::ToastKind;
use iced::advanced::text::Position;
use iced::widget::operation;
use iced::Task;
use std::collections::HashSet;
use std::path::Path;

pub fn entry_pressed(entry: FileSystemEntry, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("entry pressed: {:?}", entry);

    model.favorite_drop_index = None;
    model.narrow_selection_to = None;
    model.clear_info_overlays();

    // Captures the drag payload before changing the selection
    let is_selected = model.selected_entries.contains(&entry);
    let drag_entries = if is_selected {
        model.selected_entries.iter().cloned().collect()
    } else {
        vec![entry.clone()]
    };
    let drag_entries = TaggedEntries::new(model.file_system.clone(), drag_entries);

    match press_selection(is_selected, model.active_modifiers) {
        PressSelection::KeepUntilRelease => {
            model.narrow_selection_to = Some(entry.clone());
        }
        PressSelection::Toggle if is_selected => {
            model.selected_entries.remove(&entry);
        }
        PressSelection::Toggle => {
            model.selected_entries.insert(entry.clone());
        }
        PressSelection::Only => {
            model.selected_entries.clear();
            model.selected_entries.insert(entry.clone());
            model.anchor_entry = Some(entry.clone());
        }
        PressSelection::Range => {
            tracing::trace!(
                "selecting file_system_entries between {:?} and {:?}",
                entry.path,
                model.anchor_entry
            );

            if let Some(anchor) = &model.anchor_entry {
                model.selected_entries = select_range(anchor, &entry, shown_items(model));
            }
        }
    }

    tracing::trace!("selected entries: {:?}", model.selected_entries);
    tracing::trace!("drag entries: {:?}", drag_entries);

    model.mouse_button_down = true;

    if model.is_trash_location() {
        model.drag_state = None;
    } else {
        match drag_pressed(
            DragPayload::Entries {
                items: drag_entries,
            },
            model,
        ) {
            Ok(drag_state) => {
                tracing::trace!("path pressed drag state: {:?}", drag_state);
                model.drag_state = Some(drag_state);
            }
            Err(e) => {
                tracing::error!("Caught an error setting drag state: {:#?}", e);
                model.drag_state = None;
            }
        }
    }

    follow_search_preview(model)
}

pub fn entry_released(entry: FileSystemEntry, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("entry: {:?}", entry);

    let drag = model.drag_state.take();
    let narrow_to = model.narrow_selection_to.take();
    model.favorite_drop_index = None;
    model.mouse_button_down = false;

    match drag {
        Some(DragState::Active { payload, .. }) => match payload {
            DragPayload::Entries { items } => {
                tracing::trace!("dropped: {:?}", items);
                if let Some(folder) = entry_drop_folder(&entry, model) {
                    return drop_into(items, folder, model);
                }
                tracing::debug!("ignoring a drop onto a search result: {:?}", entry.path);
            }
            DragPayload::FavoriteSidebarItem { item, .. } => {
                tracing::warn!("UNEXPECTED item: {:?}", item);
            }
        },
        _ => {
            if narrow_to.as_ref() == Some(&entry) {
                model.selected_entries.clear();
                model.selected_entries.insert(entry.clone());
                model.anchor_entry = Some(entry);
            }
        }
    }

    follow_search_preview(model)
}

/// Returns the entry as the folder listing knows it, with its details.
/// Keyboard selections or external paths can lack details, making a folder look like a file and be
/// handed to xdg-open. Looks through the items on screen first, then looks up a local path on disk,
/// following a link to see whether it leads to a folder.
pub fn with_details(entry: FileSystemEntry, model: &Fyndyr) -> FileSystemEntry {
    if entry.metadata.is_some() {
        return entry;
    }
    let listed = model
        .file_system_entries
        .iter()
        .chain(model.search.results.iter())
        .chain(
            model
                .directory_columns
                .iter()
                .flat_map(|column| &column.entries),
        )
        .find(|known| known.path == entry.path && known.metadata.is_some());
    if let Some(known) = listed {
        return known.clone();
    }
    if !model.file_system.is_local() {
        // Remote listings always carry details; don't block on the network
        return entry;
    }
    match model.file_system.metadata(&entry.path) {
        Ok(Some(metadata)) => FileSystemEntry::new(entry.path, Some(metadata)),
        Ok(None) => entry,
        Err(error) => {
            tracing::debug!("couldn't look up {}: {error}", entry.path.display());
            entry
        }
    }
}

pub fn open_entry(entry: FileSystemEntry, model: &mut Fyndyr) -> Task<Message> {
    let entry = with_details(entry, model);
    if !entry.is_dir() && crate::message_handlers::trash::refuse_ordinary_action(model) {
        return Task::none();
    }
    tracing::debug!("opening: {:?}", entry);

    model.expanded_entries.clear();
    model.selected_entries.clear();

    model.anchor_entry = Some(entry.clone());

    if entry.is_dir() {
        model.search.close();
        model.active_entry = entry.clone();
        refresh_directory(model)
    } else if model.file_system.is_local() {
        launch(&entry.path, model);
        Task::none()
    } else {
        open_remote_file(entry, model)
    }
}

/// Downloads a remote file in the background, then opens it.
fn open_remote_file(entry: FileSystemEntry, model: &mut Fyndyr) -> Task<Message> {
    let host = model
        .active_host()
        .map(|host| format!("{}:{}", host.ip, host.port))
        .unwrap_or_else(|| model.host_ip.clone());
    let Some((cache, to)) = download_cache_root().and_then(|root| {
        let to = download_cache_path(&root, &host, &entry.path)?;
        Some((root, to))
    }) else {
        model.toasts.push(
            ToastKind::Error,
            "Couldn't open",
            format!(
                "There is nowhere to download \u{201c}{}\u{201d} to.",
                entry.name()
            ),
        );
        return Task::none();
    };
    let job = FileJob::Download {
        from: model.file_system.clone(),
        path: entry.path.clone(),
        cache,
        to,
    };
    let items = TaggedEntries::new(model.file_system.clone(), vec![entry]);
    start_job(JobKind::Open, &items, job, None, model)
}

/// Sorts the entries by the clicked list view column.
pub fn sort_entries(column: EntriesSortColumn, model: &mut Fyndyr) -> Task<Message> {
    model.sort_entry_state.toggle(column);
    resort_entries(model)
}

/// Sorts by a column chosen from a context menu's Sort By.
pub fn sort_entries_by(column: EntriesSortColumn, model: &mut Fyndyr) -> Task<Message> {
    model.context_menu_state = None;
    if !model.sort_entry_state.choose(column) {
        return Task::none();
    }
    resort_entries(model)
}

/// Re-sorts the folder and any search results with the chosen sort (kept in fyndyr.db).
fn resort_entries(model: &mut Fyndyr) -> Task<Message> {
    sort_file_system_entries(&mut model.search.results, &model.sort_entry_state);

    refresh_directory(model)
}

pub fn toggle_expanded(entry: FileSystemEntry, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("toggle_expanded entry: {:?}", entry);

    if !model.expanded_entries.remove(&entry.path) && entry.is_real_dir() {
        // A link to a folder isn't expanded, since it could lead back to an ancestor
        model.expanded_entries.insert(entry.path);
    }

    refresh_directory(model)
}

/// Shift+Right in list view: expands every selected real folder, as Finder does.
/// Resolves path-only keyboard selections against the items on screen to check they are real folders.
pub fn expand_selected_folders(model: &mut Fyndyr) -> Task<Message> {
    let selected: Vec<_> = model
        .selected_entries
        .iter()
        .map(|e| e.path.clone())
        .collect();
    let mut changed = false;
    for path in selected {
        let is_dir = shown_items(model)
            .iter()
            .find(|e| e.path == path)
            .is_some_and(|e| e.is_real_dir());
        if is_dir && !model.expanded_entries.contains(&path) {
            model.expanded_entries.insert(path);
            changed = true;
        }
    }
    if changed {
        refresh_directory(model)
    } else {
        Task::none()
    }
}

/// Right in list view: expands the current folder. A file does nothing.
pub fn expand_current_folder(model: &mut Fyndyr) -> Task<Message> {
    let Some(path) = model.anchor_entry.as_ref().map(|e| e.path.clone()) else {
        return Task::none();
    };
    let is_dir = shown_items(model)
        .iter()
        .find(|e| e.path == path)
        .is_some_and(|e| e.is_real_dir());
    if is_dir && !model.expanded_entries.contains(&path) {
        model.expanded_entries.insert(path);
        refresh_directory(model)
    } else {
        Task::none()
    }
}

/// Left in list view: collapses the current folder. A file does nothing.
pub fn collapse_current_folder(model: &mut Fyndyr) -> Task<Message> {
    let Some(path) = model.anchor_entry.as_ref().map(|e| e.path.clone()) else {
        return Task::none();
    };
    if model.expanded_entries.remove(&path) {
        refresh_directory(model)
    } else {
        Task::none()
    }
}

/// Shift+Left in list view: collapses every selected folder, as Finder does.
pub fn collapse_selected_folders(model: &mut Fyndyr) -> Task<Message> {
    let selected: Vec<_> = model
        .selected_entries
        .iter()
        .map(|e| e.path.clone())
        .collect();
    let mut changed = false;
    for path in selected {
        if model.expanded_entries.remove(&path) {
            changed = true;
        }
    }
    if changed {
        refresh_directory(model)
    } else {
        Task::none()
    }
}

fn select_range(
    anchor_entry: &FileSystemEntry,
    target_entry: &FileSystemEntry,
    entries: &[FileSystemEntry],
) -> HashSet<FileSystemEntry> {
    let mut selected = HashSet::new();

    let anchor_index = entry_node_index(anchor_entry, entries);
    let target_index = entry_node_index(target_entry, entries);

    if let (Some(anchor), Some(target)) = (anchor_index, target_index) {
        let start = anchor.min(target);
        let end = anchor.max(target);

        for entry in &entries[start..=end] {
            selected.insert(entry.clone());
        }
    }

    selected
}

fn entry_node_index(
    entry: &FileSystemEntry,
    file_system_entries: &[FileSystemEntry],
) -> Option<usize> {
    tracing::trace!("entry node index for: {:?}", entry);
    file_system_entries.iter().position(|e| e == entry)
}

pub fn entry_entered(entry: FileSystemEntry, model: &mut Fyndyr) -> Task<Message> {
    model.hover_drop_folder = entry_drop_folder(&entry, model);
    model.entry_hover_path = Some(entry.path);
    Task::none()
}

pub fn entry_exit(entry: FileSystemEntry, model: &mut Fyndyr) -> Task<Message> {
    if model.entry_hover_path.as_ref() == Some(&entry.path) {
        model.entry_hover_path = None;
        model.hover_drop_folder = None;
    }
    Task::none()
}

pub fn new_file(model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("new file: {:?}", model.active_entry);
    new_untitled("Untitled file", false, model)
}

pub fn new_folder(model: &mut Fyndyr) -> Task<Message> {
    tracing::debug!("active_path: '{:?}'", model.active_entry);
    new_untitled("Untitled folder", true, model)
}

/// Creates "Untitled file/folder" (or the next free "… 2") in the current folder and selects it.
fn new_untitled(base: &str, is_dir: bool, model: &mut Fyndyr) -> Task<Message> {
    if crate::message_handlers::trash::refuse_ordinary_action(model) {
        return Task::none();
    }

    model.context_menu_state = None;

    let fs = model.file_system.clone();
    let folder = model.operation_folder().to_path_buf();
    let base = base.to_string();
    let title = if is_dir {
        "Couldn't create a folder"
    } else {
        "Couldn't create a file"
    };
    crate::message_handlers::mutations::run_mutation(title, model, move || {
        crate::services::trash_protection::TrashProtection::for_current_user()
            .check_target(fs.as_ref(), &folder)?;
        create_untitled(fs.as_ref(), &folder, &base, is_dir)
            .map(crate::message_handlers::mutations::MutationResult::Created)
    })
}

pub fn copy_item(model: &mut Fyndyr) -> Task<Message> {
    model.context_menu_state = None;

    model.clipboard = Some(TaggedEntries::new(
        model.file_system.clone(),
        model.selected_entries.iter().cloned(),
    ));
    Task::none()
}

/// Pastes copies of the clipboard items into the current folder in the background, possibly from another file system.
/// Taken names get "copy" added; nothing is overwritten.
pub fn paste_item(model: &mut Fyndyr) -> Task<Message> {
    if crate::message_handlers::trash::refuse_ordinary_action(model) {
        return Task::none();
    }
    tracing::trace!("pasting active_entry {:?}", model.active_entry);

    model.context_menu_state = None;

    let Some(items) = model.clipboard.clone().filter(|items| !items.is_empty()) else {
        return Task::none();
    };
    let folder = model.operation_folder().to_path_buf();
    let job = items.copy_into(model.file_system.clone(), folder.clone());
    start_job(JobKind::Paste, &items, job, Some(&folder), model)
}

/// Duplicates the selected items next to themselves, as "… copy", in the background.
pub fn duplicate(model: &mut Fyndyr) -> Task<Message> {
    if crate::message_handlers::trash::refuse_ordinary_action(model) {
        return Task::none();
    }
    model.context_menu_state = None;

    let items = TaggedEntries::new(
        model.file_system.clone(),
        model.selected_entries.iter().cloned(),
    );
    if items.is_empty() {
        return Task::none();
    }
    let job = items.duplicate();
    start_job(JobKind::Duplicate, &items, job, None, model)
}

/// Returns what Compress on `entry` works on: the selection if `entry` is in it, otherwise `entry` alone, as in Finder.
pub fn compress_targets(entry: &FileSystemEntry, model: &Fyndyr) -> Vec<FileSystemEntry> {
    if model.selected_entries.contains(entry) {
        model.selected_entries.iter().cloned().collect()
    } else {
        vec![entry.clone()]
    }
}

/// Compresses into a new zip archive in the background: "name.zip" for one item, "Archive.zip" for several.
/// Nothing is overwritten; the archive is selected when done.
pub fn compress(entry: FileSystemEntry, model: &mut Fyndyr) -> Task<Message> {
    if crate::message_handlers::trash::refuse_ordinary_action(model) {
        return Task::none();
    }
    model.context_menu_state = None;

    let items = TaggedEntries::new(model.file_system.clone(), compress_targets(&entry, model));
    if items.is_empty() {
        return Task::none();
    }
    let folder = archive_folder(&items.paths(), &model.active_entry.path);
    let job = items.compress(folder);
    start_job(JobKind::Compress, &items, job, None, model)
}

pub fn start_rename(target: RenameTarget, model: &mut Fyndyr) -> Task<Message> {
    if matches!(&target, RenameTarget::Path(_))
        && crate::message_handlers::trash::refuse_ordinary_action(model)
    {
        return Task::none();
    }
    tracing::debug!("target: {:?}", target);
    let text = match &target {
        RenameTarget::FavoriteSidebarItem(target) => target.label.clone(),
        RenameTarget::Path(path) => crate::file_systems::entry::display_name(path).into_owned(),
    };

    let end = match &target {
        RenameTarget::FavoriteSidebarItem(_) => text.len(),
        RenameTarget::Path(path) => rename_selection_len(&text, entry_is_dir(path, model)),
    };
    model.rename_state = Some(RenameState { target, text });
    model.context_menu_state = None;
    // The field is built on the next view, which then selects the stem
    operation::focus(RENAME_FIELD_ID).chain(operation::text_input::select_range(
        RENAME_FIELD_ID,
        Position { line: 0, index: 0 },
        Position {
            line: 0,
            index: end,
        },
    ))
}

/// Returns whether `path` is a folder in the listing on screen.
fn entry_is_dir(path: &Path, model: &Fyndyr) -> bool {
    let listed = model
        .file_system_entries
        .iter()
        .find(|entry| entry.path == path)
        .or_else(|| {
            model
                .directory_columns
                .iter()
                .find_map(|column| column.entries.iter().find(|entry| entry.path == path))
        });
    listed.is_some_and(|entry| entry.is_dir())
}

/// Starts the rename queued by creating a file or folder, once the `generation` listing of `folder` contains it.
pub fn start_listed_rename(
    column: bool,
    generation: u64,
    folder: &Path,
    model: &mut Fyndyr,
) -> Task<Message> {
    let Some(pending) = &model.pending_rename else {
        return Task::none();
    };
    if pending.column != column || pending.generation != generation {
        return Task::none();
    }
    let Some(pending) = model.pending_rename.take() else {
        return Task::none();
    };
    if pending.path.parent() != Some(folder) {
        return Task::none();
    }
    let listed = model
        .file_system_entries
        .iter()
        .find(|entry| entry.path == pending.path)
        .or_else(|| {
            model.directory_columns.iter().find_map(|column| {
                column
                    .entries
                    .iter()
                    .find(|entry| entry.path == pending.path)
            })
        })
        .cloned();
    let Some(entry) = listed else {
        return Task::none();
    };
    // The listing can arrive after another selection; the new item owns the name field
    model.selected_entries.clear();
    model.selected_entries.insert(entry.clone());
    model.anchor_entry = Some(entry);
    start_rename(RenameTarget::Path(pending.path), model)
}

pub fn rename_changed(text: String, model: &mut Fyndyr) -> Task<Message> {
    if let Some(rename) = &mut model.rename_state {
        rename.text = text;
    }

    Task::none()
}

pub fn commit_rename(model: &mut Fyndyr) -> Task<Message> {
    let Some(rename) = model.rename_state.take() else {
        return Task::none();
    };

    match rename.target {
        RenameTarget::FavoriteSidebarItem(item) => {
            for favorite in &mut model.favorites {
                if *favorite == item {
                    favorite.label = rename.text.clone();
                }
            }
            save_favorites(model);

            Task::none()
        }
        RenameTarget::Path(old_path) => {
            if crate::message_handlers::trash::refuse_ordinary_action(model) {
                return Task::none();
            }
            let fs = model.file_system.clone();
            crate::message_handlers::mutations::run_mutation("Couldn't rename", model, move || {
                use crate::message_handlers::mutations::MutationResult;
                let protection =
                    crate::services::trash_protection::TrashProtection::for_current_user();
                protection.check_removal(fs.as_ref(), &old_path)?;
                protection.check_target(fs.as_ref(), &old_path.with_file_name(&rename.text))?;
                rename_item(fs.as_ref(), &old_path, &rename.text).map(|new| match new {
                    Some(new) => MutationResult::Renamed { old: old_path, new },
                    None => MutationResult::Unchanged,
                })
            })
        }
    }
}

/// Updates every place that refers to a renamed item, or to anything inside a renamed folder:
/// the open folder, columns, Back and Forward, previews, search results, expanded folders and the selection.
/// So columns to its right stay open and the selection stays on it.
pub fn follow_renamed_item(old: &Path, new: &Path, model: &mut Fyndyr) {
    follow_rename(&mut model.active_entry.path, old, new);
    if let Some(listed) = &mut model.listed_folder {
        follow_rename(listed, old, new);
    }
    model.forward_history.follow_rename(old, new);
    for column in &mut model.directory_columns {
        follow_rename(&mut column.path, old, new);
        if let Some(selected) = &mut column.selected {
            follow_rename(selected, old, new);
        }
        for entry in &mut column.entries {
            follow_rename(&mut entry.path, old, new);
        }
    }
    if let Some(preview) = &mut model.preview_column {
        follow_rename(&mut preview.path, old, new);
    }
    if let Some(preview) = &mut model.search.preview {
        follow_rename(&mut preview.path, old, new);
    }
    for entry in &mut model.search.results {
        follow_rename(&mut entry.path, old, new);
    }
    if let Some(anchor) = &mut model.anchor_entry {
        follow_rename(&mut anchor.path, old, new);
    }
    model.expanded_entries = std::mem::take(&mut model.expanded_entries)
        .into_iter()
        .map(|mut path| {
            follow_rename(&mut path, old, new);
            path
        })
        .collect();
    model.selected_entries = std::mem::take(&mut model.selected_entries)
        .into_iter()
        .map(|mut entry| {
            follow_rename(&mut entry.path, old, new);
            entry
        })
        .collect();
}

/// Lists the renamed item's folder again. In column view, the first column uses `refresh_directory`;
/// a column further right is listed on its own.
pub(crate) fn reload_after_rename(new_path: &Path, model: &mut Fyndyr) -> Task<Message> {
    if model.path_type == PathType::Column && !model.search.is_active() {
        if let Some(parent) = new_path.parent() {
            let is_open_folder = parent == model.active_entry.path.as_path();
            let has_column = model.directory_columns.iter().any(|c| c.path == parent);
            if !is_open_folder && has_column {
                return load_column(parent.to_path_buf(), model);
            }
        }
    }
    refresh_directory(model)
}

pub fn cancel_rename(model: &mut Fyndyr) -> Task<Message> {
    model.rename_state = None;
    Task::none()
}

pub fn navigate_to_path(
    column_index: usize,
    entry: FileSystemEntry,
    model: &mut Fyndyr,
) -> Task<Message> {
    tracing::trace!("navigating to: {:?}", entry);

    clear_directory_columns(column_index, model);

    model.directory_columns[column_index].selected = Some(entry.path.clone());
    // Sets the keyboard cursor, so the first Down in the newly opened column lands on the right row
    model.selected_entries.clear();
    model.selected_entries.insert(entry.clone());
    model.anchor_entry = Some(entry.clone());

    if entry.is_dir() {
        model.preview_column = None;
        let width = column_width_at(&model.column_view_widths, model.directory_columns.len());
        model.directory_columns.push(DirectoryColumn {
            path: entry.path.clone(),
            selected: Some(entry.path.clone()),
            width,
            ..Default::default()
        });

        let new_index = model.directory_columns.len() - 1;
        let id = model.directory_columns[new_index].scroll_id.clone();
        Task::batch([
            load_column(entry.path, model),
            operation::scrollable::snap_to(
                id,
                iced::widget::operation::scrollable::RelativeOffset::START,
                iced::widget::operation::Animation::Instant,
            ),
            crate::message_handlers::columns::reveal_pane(new_index, model),
        ])
    } else {
        model.preview_column = Some(entry.clone());

        Task::batch([
            crate::message_handlers::cache::load_info_preview(&entry, model),
            crate::message_handlers::columns::reveal_pane(column_index, model),
        ])
    }
}

fn clear_directory_columns(column_index: usize, model: &mut Fyndyr) {
    tracing::trace!("Clearing directory columns after column {}", column_index);

    if column_index + 1 < model.directory_columns.len() {
        model.file_system_entries = model.directory_columns[column_index].entries.clone();
    }
    model.directory_columns.truncate(column_index + 1);
}

pub fn start_column_resize(column_index: usize, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("resizing column {}", column_index);

    if let Some(column) = model.directory_columns.get(column_index) {
        model.column_resize_state = Some(ColumnResizeState {
            column_index,
            start_x: model.cursor_position.x,
            start_width: column.width,
        });
    }

    Task::none()
}

pub fn start_list_column_resize(column: EntriesSortColumn, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("resizing list column {}", column);

    // Starts from the widths on screen, which may be narrower than the kept ones (see `list_column_widths`)
    let cursor_x = model.cursor_position.x;
    let available = crate::ui::path::list::content::list_table_width(model);
    model.list_column_widths.start_fitted_resize(
        column,
        cursor_x,
        available,
        crate::ui::path::list::content::list_table_overhead(),
    );

    Task::none()
}

/// Caches thumbnails for images in the current folder.
pub fn load_image_preview(model: &mut Fyndyr, entry: FileSystemEntry) -> Task<Message> {
    if entry.is_dir() || !crate::message_handlers::cache::has_preview(&entry) {
        return Task::none();
    }

    if !Kind::from_path(&entry.path).is_image() {
        tracing::trace!("not an image: {}", entry.path.display());
        return Task::none();
    }

    let fs = model.file_system.clone();
    let path = entry.path;

    tracing::trace!("loading preview: {}", path.display());

    Task::perform(
        async move { get_image_handle(fs, path).await },
        |result| match result {
            Ok((path, handle)) => Message::CacheLoaded {
                load: CacheLoad::Image { path, handle },
            },
            Err(e) => Message::CacheLoadFailed {
                kind: CacheKind::Image,
                error: e,
            },
        },
    )
}
