use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::services::rename_state::{RenameState, RENAME_FIELD_ID};
use crate::services::rename_target::RenameTarget;
use crate::ui::path::icon::content::{icon_entry_range, icon_reveal_offset};
use crate::ui::path::icon::size::IconSize;
use crate::ui::path::list::content::{list_rows, shown_entries};
use crate::ui::path::path_type::PathType;
use crate::ui::search::results::shown_items;
use crate::ui::table::rows::{ScrollWindow, ScrolledTable};
use iced::widget::operation;
use iced::widget::operation::scrollable::RelativeOffset;
use iced::widget::operation::Animation;
use iced::{Size, Task};
use std::time::Instant;

pub fn window_resized(size: Size, model: &mut Fyndyr) -> Task<Message> {
    if size != model.window_size {
        model.window_size = size;
        model.window_resized_at = Some(Instant::now());
    }
    Task::batch([
        reveal_icon_anchor(model),
        crate::message_handlers::columns::reveal_selection(model),
    ])
}

/// Handles an icon size chosen with the footer's slider; kept in fyndyr.db with the layout.
pub fn set_icon_size(size: IconSize, model: &mut Fyndyr) -> Task<Message> {
    model.context_menu_state = None;
    model.icon_size = size;
    reveal_icon_anchor(model)
}

/// Ctrl+= / Ctrl+-: makes icons one size bigger or smaller, stopping at the limits. Icon view only.
pub fn step_icon_size(bigger: bool, model: &mut Fyndyr) -> Task<Message> {
    if model.path_type != PathType::Icon {
        return Task::none();
    }
    let next = if bigger {
        model.icon_size.bigger()
    } else {
        model.icon_size.smaller()
    };
    if let Some(size) = next {
        model.icon_size = size;
        return reveal_icon_anchor(model);
    }
    Task::none()
}

pub fn table_scrolled(
    table: ScrolledTable,
    window: ScrollWindow,
    model: &mut Fyndyr,
) -> Task<Message> {
    let scroll = match table {
        ScrolledTable::Entries => &mut model.list_scroll,
        ScrolledTable::SearchResults => &mut model.search.scroll,
        ScrolledTable::Devices => &mut model.network_scroll,
        ScrolledTable::IconEntries => &mut model.icon_scroll,
        ScrolledTable::IconSearchResults => &mut model.search.icon_scroll,
    };
    let previous = *scroll;
    let resized = previous.viewport_height != window.viewport_height;
    *scroll = window;

    // Virtualized rows are rebuilt as they scroll, so the rename field is refocused, with the cursor at the end,
    // whenever its row is built again
    let icon_grid = matches!(
        table,
        ScrolledTable::IconEntries | ScrolledTable::IconSearchResults
    );
    let focus = if renaming_row_built(table, window, model)
        && (!icon_grid || !renaming_row_built(table, previous, model))
    {
        operation::focus(RENAME_FIELD_ID)
            .chain(operation::text_input::move_cursor_to_end(RENAME_FIELD_ID))
    } else {
        Task::none()
    };
    if resized && icon_grid {
        Task::batch([focus, reveal_icon_anchor(model)])
    } else {
        focus
    }
}

fn renaming_row_built(table: ScrolledTable, window: ScrollWindow, model: &Fyndyr) -> bool {
    let Some(RenameState {
        target: RenameTarget::Path(path),
        ..
    }) = &model.rename_state
    else {
        return false;
    };
    let entries = match table {
        ScrolledTable::Entries | ScrolledTable::IconEntries => &model.file_system_entries,
        ScrolledTable::SearchResults | ScrolledTable::IconSearchResults => &model.search.results,
        ScrolledTable::Devices => return false,
    };
    let shown = shown_entries(entries, model);
    shown
        .iter()
        .position(|entry| &entry.path == path)
        .is_some_and(|index| {
            if matches!(
                table,
                ScrolledTable::IconEntries | ScrolledTable::IconSearchResults
            ) {
                icon_entry_range(&window, shown.len(), model).contains(&index)
            } else {
                list_rows(&window, shown.len(), model).contains(&index)
            }
        })
}

/// Finder's New Window: opens a second process at the default location.
pub fn open_new_window(model: &mut Fyndyr) -> Task<Message> {
    if let Err(error) = crate::app::launch::spawn_default_window() {
        model.toasts.push(
            crate::ui::toast::state::ToastKind::Error,
            "Couldn't open a new window",
            error.to_string(),
        );
    }
    Task::none()
}

pub fn not_implemented(free_text: String, _model: &mut Fyndyr) -> Task<Message> {
    tracing::warn!("Not implemented: {:#?}", free_text);
    Task::none()
}

/// Reveals an icon's row in the model and scrolls the widget to it. No file reads or thumbnail tasks are scheduled.
pub fn reveal_icon_index(index: usize, count: usize, model: &mut Fyndyr) -> Task<Message> {
    // Column search uses the same linear keyboard navigation as icon and list views
    if model.path_type == PathType::Column && model.search.is_active() {
        return crate::message_handlers::columns::reveal_index(
            model.search.column_results_id.clone(),
            index,
            count,
            model,
        );
    }
    if model.path_type != PathType::Icon || count == 0 {
        return Task::none();
    }
    let search = model.search.is_active();
    let scroll = if search {
        model.search.icon_scroll
    } else {
        model.icon_scroll
    };
    let (target, maximum) = icon_reveal_offset(&scroll, index, count, model);
    if search {
        model.search.icon_scroll.scroll_y = target;
    } else {
        model.icon_scroll.scroll_y = target;
    }
    let id = if search {
        model.search.icon_results_id.clone()
    } else {
        model.icon_id.clone()
    };
    let scroll = operation::scrollable::snap_to(
        id,
        RelativeOffset {
            x: 0.0,
            y: if maximum > 0.0 { target / maximum } else { 0.0 },
        },
        Animation::Instant,
    );
    if matches!(
        model.rename_state.as_ref().map(|rename| &rename.target),
        Some(RenameTarget::Path(_))
    ) {
        scroll
            .chain(operation::focus(RENAME_FIELD_ID))
            .chain(operation::text_input::move_cursor_to_end(RENAME_FIELD_ID))
    } else {
        scroll
    }
}

fn reveal_icon_anchor(model: &mut Fyndyr) -> Task<Message> {
    if model.path_type != PathType::Icon {
        return Task::none();
    }
    let path = match model.rename_state.as_ref().map(|rename| &rename.target) {
        Some(RenameTarget::Path(path)) => Some(path),
        _ => model.anchor_entry.as_ref().map(|entry| &entry.path),
    };
    let Some(path) = path else {
        return Task::none();
    };
    let entries = shown_entries(shown_items(model), model);
    let count = entries.len();
    let index = entries.iter().position(|entry| &entry.path == path);
    drop(entries);
    if let Some(index) = index {
        reveal_icon_index(index, count, model)
    } else {
        Task::none()
    }
}
