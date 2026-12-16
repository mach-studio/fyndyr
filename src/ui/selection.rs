use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::message_handlers::entry::navigate_to_path;
use crate::message_handlers::listing::refresh_directory;
use crate::ui::path::icon::content::icon_columns;
use crate::ui::path::path_type::PathType;
use crate::ui::search::results::shown_items;
use iced::Task;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavigationDirection {
    Up,
    Down,
    Left,
    Right,
}

// Moves the cursor, the moving end of a Shift selection, like Finder.
// List: Up/Down one row. Icon: Left/Right one icon, Up/Down one grid row.
// Column: Up/Down within the active column; Left/Right between columns.
pub fn handle_navigation(
    model: &mut Fyndyr,
    direction: NavigationDirection,
    is_ctrl: bool,
    is_shift: bool,
) -> Task<Message> {
    match view_kind(model) {
        PathType::Column if !model.search.is_active() => {
            handle_column_navigation(model, direction, is_ctrl, is_shift)
        }
        _ => {
            if let Some((index, count)) =
                handle_linear_navigation(model, direction, is_ctrl, is_shift)
            {
                crate::message_handlers::window::reveal_icon_index(index, count, model)
            } else {
                Task::none()
            }
        }
    }
}

/// List and icon view, and search results shown as one flat column.
fn handle_linear_navigation(
    model: &mut Fyndyr,
    direction: NavigationDirection,
    is_ctrl: bool,
    is_shift: bool,
) -> Option<(usize, usize)> {
    let items = navigable_items(model);
    let len = items.len();
    if len == 0 {
        return None;
    }
    let has_selection = items
        .iter()
        .any(|entry| model.selected_entries.contains(*entry));
    let current_idx = cursor_in(&items, model, direction);
    let new_idx = if has_selection {
        next_icon_index(model, current_idx, direction, len)
    } else {
        match direction {
            NavigationDirection::Up | NavigationDirection::Left => len - 1,
            NavigationDirection::Down | NavigationDirection::Right => 0,
        }
    };
    if new_idx == current_idx && has_selection {
        return Some((new_idx, len));
    }
    // Keeps the item's details, since opening it needs to know whether it's a folder
    let chosen = FileSystemEntry::clone(items[new_idx]);
    // Computes the Shift range over the full filtered sequence, including offscreen items
    let range = if is_shift && !is_ctrl {
        model.anchor_entry.as_ref().and_then(|anchor| {
            items
                .iter()
                .position(|entry| entry.path == anchor.path)
                .map(|start| {
                    items[start.min(new_idx)..=start.max(new_idx)]
                        .iter()
                        .map(|entry| (*entry).clone())
                        .collect()
                })
        })
    } else {
        None
    };
    drop(items);
    if let Some(range) = range {
        model.selected_entries = range;
    } else {
        update_selection(model, chosen, is_ctrl, false);
    }
    Some((new_idx, len))
}

/// Returns the items the keyboard can land on: those actually drawn.
/// Must match what the views show, or arrows would land on invisible items.
fn navigable_items(model: &Fyndyr) -> Vec<&FileSystemEntry> {
    shown_items(model)
        .iter()
        .filter(|e| model.settings.show_hidden_files || !e.is_hidden())
        .filter(|e| model.settings.show_readonly_files || !e.is_readonly())
        .collect()
}

fn cursor_in(items: &[&FileSystemEntry], model: &Fyndyr, direction: NavigationDirection) -> usize {
    let index_of = |entry: &FileSystemEntry| items.iter().position(|e| e.path == entry.path);
    if let Some(anchor) = &model.anchor_entry {
        if let Some(anchor_idx) = index_of(anchor) {
            if model.selected_entries.len() > 1 {
                return items
                    .iter()
                    .enumerate()
                    .filter_map(|(index, entry)| {
                        model.selected_entries.contains(*entry).then_some(index)
                    })
                    .max_by_key(|index| index.abs_diff(anchor_idx))
                    .unwrap_or(anchor_idx);
            }
            return anchor_idx;
        }
    }
    match direction {
        NavigationDirection::Up | NavigationDirection::Left => items.len().saturating_sub(1),
        NavigationDirection::Down | NavigationDirection::Right => 0,
    }
}

/// Returns the next icon index. Left/Right stop at the row's ends, Up/Down at the first and last rows.
fn next_icon_index(
    model: &Fyndyr,
    current: usize,
    direction: NavigationDirection,
    len: usize,
) -> usize {
    if view_kind(model) != PathType::Icon {
        return calculate_new_index(current, direction, 1, len);
    }
    let columns = icon_columns(model).max(1);
    let col = current % columns;
    match direction {
        NavigationDirection::Left => {
            if col == 0 {
                current
            } else {
                current - 1
            }
        }
        NavigationDirection::Right => {
            let end_of_row = (current - col + columns - 1).min(len - 1);
            if current >= end_of_row {
                current
            } else {
                current + 1
            }
        }
        NavigationDirection::Up => current.saturating_sub(columns),
        NavigationDirection::Down => {
            let next = current + columns;
            if next >= len {
                current
            } else {
                next
            }
        }
    }
}

/// Moves within the active column, or between columns.
fn handle_column_navigation(
    model: &mut Fyndyr,
    direction: NavigationDirection,
    is_ctrl: bool,
    is_shift: bool,
) -> Task<Message> {
    let Some(column_index) = active_column_index(model) else {
        return Task::none();
    };
    // Only the drawn rows, so arrows can't land on hidden or read-only items
    let entries = visible_column_entries(model, column_index);
    if entries.is_empty() && !matches!(direction, NavigationDirection::Left) {
        return Task::none();
    }

    let id = model.directory_columns[column_index].scroll_id.clone();
    let count = entries.len();
    match direction {
        NavigationDirection::Left => {
            drop(entries);
            column_back(model, column_index, is_ctrl, is_shift)
        }
        NavigationDirection::Right => {
            let current = column_cursor_index(&entries, model, direction);
            let Some(entry) = entries
                .get(current)
                .map(|entry| FileSystemEntry::clone(entry))
            else {
                return Task::none();
            };
            drop(entries);
            if !entry.is_dir() {
                return Task::none();
            }
            model.select_first_column = Some(entry.path.clone());
            navigate_to_path(column_index, entry, model)
        }
        NavigationDirection::Up | NavigationDirection::Down => {
            let has_selection = entries
                .iter()
                .any(|entry| model.selected_entries.contains(*entry));
            let new_idx = if !has_selection {
                if direction == NavigationDirection::Up {
                    count - 1
                } else {
                    0
                }
            } else {
                let current = column_cursor_index(&entries, model, direction);
                if direction == NavigationDirection::Up {
                    current.saturating_sub(1)
                } else {
                    (current + 1).min(count - 1)
                }
            };
            let chosen = FileSystemEntry::clone(entries[new_idx]);
            let range = if is_shift && !is_ctrl {
                model.anchor_entry.as_ref().and_then(|anchor| {
                    entries
                        .iter()
                        .position(|entry| entry.path == anchor.path)
                        .map(|a| {
                            entries[a.min(new_idx)..=a.max(new_idx)]
                                .iter()
                                .map(|entry| (*entry).clone())
                                .collect()
                        })
                })
            } else {
                None
            };
            drop(entries);
            // Child panes and previews belong to the previous cursor; Right opens a newly selected folder
            if column_index + 1 < model.directory_columns.len() {
                model.file_system_entries = model.directory_columns[column_index].entries.clone();
            }
            model.directory_columns.truncate(column_index + 1);
            model.directory_columns[column_index].selected = Some(chosen.path.clone());
            if let Some(range) = range {
                model.selected_entries = range;
            } else {
                update_selection(model, chosen.clone(), is_ctrl, false);
            }
            let preview = crate::message_handlers::columns::follow_preview(&chosen, model);
            Task::batch([
                preview,
                crate::message_handlers::columns::reveal_index(id, new_idx, count, model),
            ])
        }
    }
}

/// Returns the rows a column draws: hidden and read-only ones only when enabled.
fn visible_column_entries(model: &Fyndyr, column_index: usize) -> Vec<&FileSystemEntry> {
    model.directory_columns[column_index]
        .entries
        .iter()
        .filter(|e| model.settings.show_hidden_files || !e.is_hidden())
        .filter(|e| model.settings.show_readonly_files || !e.is_readonly())
        .collect()
}

/// Handles Left in column view: closes the child column and selects the parent item,
/// or from the root column opens the parent folder, up to the filesystem root (Finder).
fn column_back(
    model: &mut Fyndyr,
    column_index: usize,
    is_ctrl: bool,
    _is_shift: bool,
) -> Task<Message> {
    if column_index > 0 {
        model.file_system_entries = model.directory_columns[column_index - 1].entries.clone();
        model.directory_columns.truncate(column_index);
        model.preview_column = None;
        model.selected_entries.clear();
        model.anchor_entry = None;
        if let Some(parent_path) = model.directory_columns[column_index - 1].selected.clone() {
            update_selection(
                model,
                FileSystemEntry {
                    path: parent_path,
                    metadata: None,
                },
                is_ctrl,
                false,
            );
        }
        return crate::message_handlers::columns::reveal_selection(model);
    }

    let Some(parent) = model.active_entry.path.parent() else {
        return Task::none();
    };
    if parent.as_os_str().is_empty() || parent == model.active_entry.path {
        return Task::none();
    }
    model.directory_columns.clear();
    model.selected_entries.clear();
    model.anchor_entry = None;
    model.preview_column = None;
    model.active_entry = FileSystemEntry {
        path: parent.to_path_buf(),
        metadata: None,
    };
    refresh_directory(model)
}

/// Returns the cursor within one column's visible entries.
fn column_cursor_index(
    entries: &[&FileSystemEntry],
    model: &Fyndyr,
    direction: NavigationDirection,
) -> usize {
    cursor_in(entries, model, direction)
}

/// Returns the column the keyboard is in: the one holding the anchor, else the rightmost with a selection, else the last.
fn active_column_index(model: &Fyndyr) -> Option<usize> {
    if model.directory_columns.is_empty() {
        return None;
    }
    if let Some(anchor) = &model.anchor_entry {
        // Matches by entries, not `selected`, which for a newly opened column is the folder just opened
        if let Some(i) = model
            .directory_columns
            .iter()
            .position(|c| c.entries.iter().any(|e| e == anchor))
        {
            return Some(i);
        }
    }
    model
        .directory_columns
        .iter()
        .enumerate()
        .rev()
        .find(|(_, c)| c.entries.iter().any(|e| model.selected_entries.contains(e)))
        .map(|(i, _)| i)
        .or(Some(model.directory_columns.len() - 1))
}

fn update_selection(model: &mut Fyndyr, new_entry: FileSystemEntry, is_ctrl: bool, is_shift: bool) {
    if is_ctrl {
        if model.selected_entries.contains(&new_entry) {
            model.selected_entries.remove(&new_entry);
        } else {
            model.selected_entries.insert(new_entry.clone());
            model.anchor_entry = Some(new_entry);
        }
    } else if is_shift {
        if let Some(anchor_entry) = &model.anchor_entry {
            let (anchor_idx_opt, _) = get_index_info(model, &anchor_entry.clone());
            let (new_idx_opt, _) = get_index_info(model, &new_entry.clone());

            if let (Some(anchor_idx), Some(new_idx)) = (anchor_idx_opt, new_idx_opt) {
                model.selected_entries.clear();
                let start = anchor_idx.min(new_idx);
                let end = anchor_idx.max(new_idx);

                for i in start..=end {
                    let p = get_path_at_index(model, i);
                    model.selected_entries.insert(FileSystemEntry {
                        path: p,
                        metadata: None,
                    });
                }
            }
        } else {
            model.selected_entries.clear();
            model.selected_entries.insert(new_entry.clone());
            model.anchor_entry = Some(new_entry);
        }
    } else {
        model.selected_entries.clear();
        model.selected_entries.insert(new_entry.clone());
        model.anchor_entry = Some(new_entry);
    }
}

/// Returns the selected item, if exactly one is selected.
pub fn sole_selected(model: &Fyndyr) -> Option<&FileSystemEntry> {
    if model.selected_entries.len() == 1 {
        model.selected_entries.iter().next()
    } else {
        None
    }
}

/// Returns the keyboard cursor if selected, otherwise the sole selected item. Opening and Get Info use it.
pub fn primary_selected(model: &Fyndyr) -> Option<&FileSystemEntry> {
    if let Some(anchor) = model.anchor_entry.as_ref() {
        if let Some(entry) = model
            .selected_entries
            .iter()
            .find(|entry| entry.path == anchor.path)
        {
            return Some(entry);
        }
    }
    sole_selected(model)
}

pub fn select_all(model: &mut Fyndyr) {
    model.selected_entries.clear();

    match view_kind(model) {
        PathType::List | PathType::Icon => {
            let items = shown_items(model).to_vec();
            model.anchor_entry = items.first().cloned();
            model.selected_entries.extend(items);
        }
        PathType::Column => {
            for column in &model.directory_columns {
                tracing::trace!("inserting selected directory column {:?}", column);
                model.selected_entries.insert(FileSystemEntry {
                    path: column.path.clone(),
                    metadata: None,
                });
            }
            if let Some(first) = model.directory_columns.first() {
                model.anchor_entry = Some(FileSystemEntry {
                    path: first.path.clone(),
                    metadata: None,
                });
            }
        }
    }
}

pub fn deselect_all(model: &mut Fyndyr) {
    model.selected_entries.clear();
    model.anchor_entry = None;
}

fn get_index_info(model: &Fyndyr, entry: &FileSystemEntry) -> (Option<usize>, usize) {
    match view_kind(model) {
        PathType::List | PathType::Icon => {
            let items = shown_items(model);
            (items.iter().position(|e| e == entry), items.len())
        }
        PathType::Column => {
            let idx = model
                .directory_columns
                .iter()
                .position(|c| c.entries.iter().any(|e| e == entry));
            tracing::trace!("getting directory column for {:?} at {:?}", entry.path, idx);
            (idx, model.directory_columns.len())
        }
    }
}

fn get_path_at_index(model: &Fyndyr, index: usize) -> PathBuf {
    match view_kind(model) {
        PathType::List | PathType::Icon => shown_items(model)[index].path.clone(),
        PathType::Column => model.directory_columns[index].path.clone(),
    }
}

/// Returns the keyboard layout: search results in column view are one flat column, so move like a list.
fn view_kind(model: &Fyndyr) -> PathType {
    match model.path_type {
        PathType::Column if model.search.is_active() => PathType::List,
        path_type => path_type,
    }
}

fn calculate_new_index(
    current_idx: usize,
    direction: NavigationDirection,
    step: usize,
    max_len: usize,
) -> usize {
    match direction {
        NavigationDirection::Up | NavigationDirection::Left => current_idx.saturating_sub(step),
        NavigationDirection::Down | NavigationDirection::Right => {
            (current_idx + step).min(max_len.saturating_sub(1))
        }
    }
}
