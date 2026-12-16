//! Viewport and interaction state for virtualized directory and result columns.
use crate::app::{message::Message, model::Fyndyr};
use crate::file_systems::entry::FileSystemEntry;
use crate::message_handlers::drop::{dragged_items, drop_into};
use crate::services::drag_and_drop::rules::autoscroll_step;
use crate::services::drag_and_drop::{payload::DragPayload, state::DragState};
use crate::services::rename_state::RENAME_FIELD_ID;
use crate::services::rename_target::RenameTarget;
use crate::ui::path::column::content::{
    column_reveal_offset, column_rows, visible_entries, COLUMN_GRIP_WIDTH, COLUMN_SEPARATOR,
    PREVIEW_COLUMN_WIDTH, SEARCH_COLUMN_WIDTH,
};
use crate::ui::path::path_type::PathType;
use crate::ui::table::rows::ScrollWindow;
use iced::widget::operation::{scrollable::RelativeOffset, Animation};
use iced::widget::{operation, Id};
use iced::Task;
use std::path::Path;

#[derive(Clone, Copy)]
enum Pane {
    Directory(usize),
    Search,
}

fn pane(model: &Fyndyr, id: &Id) -> Option<Pane> {
    if model.path_type != PathType::Column {
        return None;
    }
    if model.search.is_active() {
        return (id == &model.search.column_results_id).then_some(Pane::Search);
    }
    model
        .directory_columns
        .iter()
        .position(|column| &column.scroll_id == id)
        .map(Pane::Directory)
}

fn entries(model: &Fyndyr, pane: Pane) -> &[FileSystemEntry] {
    match pane {
        Pane::Directory(index) => &model.directory_columns[index].entries,
        Pane::Search => &model.search.results,
    }
}

fn window(model: &Fyndyr, pane: Pane) -> ScrollWindow {
    match pane {
        Pane::Directory(index) => model.directory_columns[index].scroll,
        Pane::Search => model.search.column_scroll,
    }
}

fn window_mut(model: &mut Fyndyr, pane: Pane) -> &mut ScrollWindow {
    match pane {
        Pane::Directory(index) => &mut model.directory_columns[index].scroll,
        Pane::Search => &mut model.search.column_scroll,
    }
}

fn preferred_path(model: &Fyndyr) -> Option<&Path> {
    match model.rename_state.as_ref().map(|rename| &rename.target) {
        Some(RenameTarget::Path(path)) => Some(path),
        _ => model
            .anchor_entry
            .as_ref()
            .map(|entry| entry.path.as_path()),
    }
}

fn selection_target(model: &Fyndyr) -> Option<(Id, usize, usize)> {
    if model.path_type != PathType::Column {
        return None;
    }
    let path = preferred_path(model)?;
    if model.search.is_active() {
        let shown = visible_entries(&model.search.results, model);
        let index = shown.iter().position(|entry| entry.path == path)?;
        return Some((model.search.column_results_id.clone(), index, shown.len()));
    }
    model.directory_columns.iter().find_map(|column| {
        let shown = visible_entries(&column.entries, model);
        shown
            .iter()
            .position(|entry| entry.path == path)
            .map(|index| (column.scroll_id.clone(), index, shown.len()))
    })
}

/// Returns the column that Page Up/Down and Home/End scroll: the search results, the column holding the
/// selection or renamed item, or else the deepest column.
pub fn paging_target(model: &Fyndyr) -> Option<(Id, ScrollWindow)> {
    if model.path_type != PathType::Column {
        return None;
    }
    if model.search.is_active() {
        return Some((
            model.search.column_results_id.clone(),
            model.search.column_scroll,
        ));
    }
    let holding = preferred_path(model).and_then(|path| {
        model
            .directory_columns
            .iter()
            .find(|column| column.entries.iter().any(|entry| entry.path == path))
    });
    holding
        .or(model.directory_columns.last())
        .map(|column| (column.scroll_id.clone(), column.scroll))
}

pub fn reveal_selection(model: &mut Fyndyr) -> Task<Message> {
    if let Some((id, index, count)) = selection_target(model) {
        reveal_index(id, index, count, model)
    } else {
        Task::none()
    }
}

pub fn reveal_index(id: Id, index: usize, count: usize, model: &mut Fyndyr) -> Task<Message> {
    let Some(pane) = pane(model, &id) else {
        return Task::none();
    };
    if count == 0 {
        return Task::none();
    }
    let (offset, maximum) =
        column_reveal_offset(&window(model, pane), index, count, model.window_size.height);
    window_mut(model, pane).scroll_y = offset;
    let vertical = operation::scrollable::snap_to(
        id,
        RelativeOffset {
            x: 0.0,
            y: if maximum > 0.0 { offset / maximum } else { 0.0 },
        },
        Animation::Instant,
    );
    let horizontal = reveal_pane(
        match pane {
            Pane::Directory(index) => index,
            Pane::Search => 0,
        },
        model,
    );
    let task = Task::batch([vertical, horizontal]);
    if matches!(
        model.rename_state.as_ref().map(|rename| &rename.target),
        Some(RenameTarget::Path(_))
    ) {
        task.chain(rename_focus())
    } else {
        task
    }
}

fn rename_focus() -> Task<Message> {
    operation::focus(RENAME_FIELD_ID)
        .chain(operation::text_input::move_cursor_to_end(RENAME_FIELD_ID))
}

pub fn column_scrolled(id: Id, next: ScrollWindow, model: &mut Fyndyr) -> Task<Message> {
    let Some(pane) = pane(model, &id) else {
        return Task::none();
    };
    if !next.scroll_y.is_finite() || !next.viewport_height.is_finite() {
        return Task::none();
    }
    let previous = window(model, pane);
    let refocus = if let Some(RenameTarget::Path(path)) =
        model.rename_state.as_ref().map(|rename| &rename.target)
    {
        let shown = visible_entries(entries(model, pane), model);
        shown
            .iter()
            .position(|entry| &entry.path == path)
            .is_some_and(|index| {
                column_rows(&next, shown.len(), model.window_size.height).contains(&index)
                    && !column_rows(&previous, shown.len(), model.window_size.height)
                        .contains(&index)
            })
    } else {
        false
    };
    *window_mut(model, pane) = next;
    let focus = if refocus {
        rename_focus()
    } else {
        Task::none()
    };
    if previous.viewport_height != next.viewport_height {
        if let Some((target, index, count)) =
            selection_target(model).filter(|(target, _, _)| target == &id)
        {
            return Task::batch([focus, reveal_index(target, index, count, model)]);
        }
    }
    focus
}

/// Returns the strip's start and end and its total extent, using the same gutters as the view.
pub fn pane_geometry(index: usize, model: &Fyndyr) -> Option<(f32, f32, f32)> {
    if model.search.is_active() {
        return (index == 0).then(|| {
            let shown_preview = model.search.preview.as_ref().is_some_and(|entry| {
                model.selected_entries.len() == 1
                    && model.selected_entries.contains(entry)
                    && model.search.results.contains(entry)
            });
            let preview = if shown_preview {
                PREVIEW_COLUMN_WIDTH
            } else {
                0.0
            };
            (
                0.0,
                SEARCH_COLUMN_WIDTH,
                SEARCH_COLUMN_WIDTH + COLUMN_SEPARATOR + preview,
            )
        });
    }
    let column = model.directory_columns.get(index)?;
    let step = |width: f32| width + COLUMN_SEPARATOR + COLUMN_GRIP_WIDTH;
    let start: f32 = model.directory_columns[..index]
        .iter()
        .map(|column| step(column.width))
        .sum();
    let total: f32 = model
        .directory_columns
        .iter()
        .map(|column| step(column.width))
        .sum();
    Some((
        start,
        start + column.width,
        total
            + if model.preview_column.is_some() {
                PREVIEW_COLUMN_WIDTH
            } else {
                0.0
            },
    ))
}

pub fn reveal_pane(index: usize, model: &mut Fyndyr) -> Task<Message> {
    let Some((start, end, total)) = pane_geometry(index, model) else {
        return Task::none();
    };
    let width = if model.column_strip.viewport_width > 0.0 {
        model.column_strip.viewport_width
    } else {
        (model.window_size.width - model.sidebar_width.layout_width()).max(1.0)
    };
    let maximum = (total - width).max(0.0);
    let current = model.column_strip.offset.clamp(0.0, maximum);
    let offset = if end - start > width || start < current {
        start
    } else if end > current + width {
        end - width
    } else {
        current
    };
    model.column_strip.offset = offset.clamp(0.0, maximum);
    operation::scrollable::snap_to(
        model.column_strip.id.clone(),
        RelativeOffset {
            x: if maximum > 0.0 {
                model.column_strip.offset / maximum
            } else {
                0.0
            },
            y: 0.0,
        },
        Animation::Instant,
    )
}

pub fn strip_scrolled(id: Id, offset: f32, width: f32, model: &mut Fyndyr) -> Task<Message> {
    if model.path_type != PathType::Column
        || id != model.column_strip.id
        || !offset.is_finite()
        || !width.is_finite()
    {
        return Task::none();
    }
    let resized = width != model.column_strip.viewport_width;
    model.column_strip.offset = offset.max(0.0);
    model.column_strip.viewport_width = width.max(0.0);
    if resized {
        reveal_selection(model)
    } else {
        Task::none()
    }
}

pub fn drag_moved(id: Id, y: Option<f32>, model: &mut Fyndyr) -> Task<Message> {
    if y.is_none() {
        if model.autoscroll_column.as_ref() == Some(&id) {
            model.autoscroll_column = None;
            model.autoscroll = None;
        }
        return Task::none();
    }
    let Some(pane) = pane(model, &id) else {
        return Task::none();
    };
    let step = y.and_then(|y| autoscroll_step(y, window(model, pane).viewport_height));
    if dragged_items(model).is_some() {
        model.autoscroll_column = Some(id);
        model.autoscroll = step;
    }
    Task::none()
}

pub fn released(id: Id, model: &mut Fyndyr) -> Task<Message> {
    model.autoscroll = None;
    model.autoscroll_column = None;
    let Some(Pane::Directory(index)) = pane(model, &id) else {
        return Task::none();
    };
    let folder = model.directory_columns[index].path.clone();
    let Some(DragState::Active {
        payload: DragPayload::Entries { items },
        ..
    }) = model.drag_state.take()
    else {
        return Task::none();
    };
    drop_into(items, folder, model)
}

/// Registers the same drag payload as the other views before the click's navigation changes the selection.
pub fn entry_pressed(index: usize, entry: FileSystemEntry, model: &mut Fyndyr) -> Task<Message> {
    if model.path_type != PathType::Column || model.search.is_active() {
        return Task::none();
    }
    let Some(column) = model.directory_columns.get(index) else {
        return Task::none();
    };
    if entry.path.parent() != Some(column.path.as_path()) {
        return Task::none();
    }
    let modifiers = model.active_modifiers;
    let preserve = modifiers.is_empty()
        && model.selected_entries.len() > 1
        && model.selected_entries.contains(&entry);
    let saved = preserve.then(|| (model.selected_entries.clone(), model.anchor_entry.clone()));
    let range = if modifiers.shift() {
        let shown = visible_entries(&column.entries, model);
        model.anchor_entry.as_ref().and_then(|anchor| {
            let a = shown.iter().position(|item| item.path == anchor.path)?;
            let b = shown.iter().position(|item| item.path == entry.path)?;
            Some(
                shown[a.min(b)..=a.max(b)]
                    .iter()
                    .map(|item| FileSystemEntry::new(item.path.clone(), None))
                    .collect(),
            )
        })
    } else {
        None
    };
    let pressed = crate::message_handlers::entry::entry_pressed(entry.clone(), model);
    if !modifiers.is_empty() {
        if index + 1 < model.directory_columns.len() {
            model.file_system_entries = model.directory_columns[index].entries.clone();
        }
        model.directory_columns.truncate(index + 1);
        model.directory_columns[index].selected = Some(entry.path.clone());
        if modifiers.shift() {
            if let Some(range) = range {
                model.selected_entries = range;
            } else {
                model.selected_entries.clear();
                model.selected_entries.insert(entry.clone());
                model.anchor_entry = Some(entry.clone());
            }
        }
        let preview = follow_preview(&entry, model);
        return Task::batch([pressed, preview, reveal_pane(index, model)]);
    }
    let navigation = crate::message_handlers::entry::navigate_to_path(index, entry, model);
    if let Some((selection, anchor)) = saved {
        model.selected_entries = selection;
        model.anchor_entry = anchor;
        model.preview_column = None;
    }
    Task::batch([pressed, navigation])
}

pub fn follow_preview(entry: &FileSystemEntry, model: &mut Fyndyr) -> Task<Message> {
    if entry.is_dir() || model.selected_entries.len() != 1 {
        model.preview_column = None;
        Task::none()
    } else {
        model.preview_column = Some(entry.clone());
        crate::message_handlers::cache::load_info_preview(entry, model)
    }
}

pub fn autoscroll(step: f32, model: &mut Fyndyr) -> Task<Message> {
    let Some(id) = model
        .autoscroll_column
        .clone()
        .filter(|id| pane(model, id).is_some())
    else {
        model.autoscroll = None;
        model.autoscroll_column = None;
        return Task::none();
    };
    operation::scrollable::scroll_by(
        id,
        iced::widget::operation::scrollable::AbsoluteOffset { x: 0.0, y: step },
        Animation::Instant,
    )
}

/// Resolves the selection against the newly loaded entries when re-entering column view,
/// rather than showing a preview left over from another view.
pub fn sync_preview(model: &mut Fyndyr) -> Task<Message> {
    if model.path_type != PathType::Column || model.search.is_active() {
        return Task::none();
    }
    let selected = if model.selected_entries.len() == 1 {
        model
            .directory_columns
            .iter()
            .flat_map(|column| &column.entries)
            .find(|entry| model.selected_entries.contains(*entry))
            .cloned()
    } else {
        None
    };
    if let Some(entry) = selected {
        follow_preview(&entry, model)
    } else {
        model.preview_column = None;
        Task::none()
    }
}
