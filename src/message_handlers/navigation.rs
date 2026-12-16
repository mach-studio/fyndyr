use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::message_handlers::cache::load_search_previews;
use crate::message_handlers::host::refresh_host;
use crate::message_handlers::listing::refresh_directory;
use crate::message_handlers::search::follow_search_preview;
use crate::ui::path::path_type::PathType;
use crate::ui::sidebar::selection::SidebarSelection;
use crate::ui::table::rows::ScrollWindow;
use iced::widget::operation;
use iced::widget::operation::scrollable::RelativeOffset;
use iced::widget::operation::Animation;
use iced::Task;
use std::path::{Path, PathBuf};

pub fn go_back(model: &mut Fyndyr) -> Task<Message> {
    let current = crate::services::forward_history::Location::of(model);
    let Some(location) = model.forward_history.go_back(current) else {
        return Task::none();
    };
    restore_location(location, model)
}

pub fn go_forward(model: &mut Fyndyr) -> Task<Message> {
    let current = crate::services::forward_history::Location::of(model);
    let Some(location) = model.forward_history.go_forward(current) else {
        return Task::none();
    };
    restore_location(location, model)
}

fn restore_location(
    location: crate::services::forward_history::Location,
    model: &mut Fyndyr,
) -> Task<Message> {
    model.stop_folder_loads();
    model.search.close();
    model.clear_info_overlays();
    model.selected_entries.clear();
    model.anchor_entry = None;
    model.expanded_entries.clear();
    model.directory_columns.clear();
    model.preview_column = None;
    model.select_first_column = None;
    model.rename_state = None;
    model.drag_state = None;
    model.file_system = location.fs;
    model.host_ip = location.host_ip;
    model.selected_sidebar = location.sidebar;
    model.active_entry = FileSystemEntry::new(location.path, None);
    match &model.selected_sidebar {
        SidebarSelection::Network => crate::message_handlers::network::refresh_network(model),
        SidebarSelection::Host | SidebarSelection::RemoteHost(_) => {
            if let Some(connection) = model.host_connections.get(&model.host_ip) {
                let host = connection.host().clone();
                refresh_host(host, model)
            } else {
                Task::none()
            }
        }
        _ => refresh_directory(model),
    }
}

/// Goes up to the parent of the deepest folder being browsed, independent of history.
pub fn go_up(model: &mut Fyndyr) -> Task<Message> {
    if !matches!(model.selected_sidebar, SidebarSelection::Favorite(..)) {
        return Task::none();
    }
    let folder = model.operation_folder();
    let Some(parent) = folder.parent().map(Path::to_path_buf) else {
        return Task::none();
    };
    open_path(parent, model)
}

/// Opens a folder from the footer's path bar.
pub fn open_path(path: PathBuf, model: &mut Fyndyr) -> Task<Message> {
    model.search.close();
    model.directory_columns.clear();
    model.selected_entries.clear();
    model.expanded_entries.clear();
    model.active_entry = FileSystemEntry {
        path,
        metadata: None,
    };
    refresh_directory(model)
}

pub fn toggle_favorite_type(mode: PathType, model: &mut Fyndyr) -> Task<Message> {
    let leaving_columns = model.path_type == PathType::Column
        && mode != PathType::Column
        && !model.search.is_active();
    if leaving_columns {
        // Keeps the shown folder and the operation target in sync when changing views
        let folder = model.operation_folder().to_path_buf();
        model.active_entry = FileSystemEntry::new(folder, None);
        model.directory_columns.clear();
        model.preview_column = None;
    }
    let changed = model.path_type != mode;
    model.path_type = mode;
    // Scroll state can survive a view change, so resets the offset rather than reusing list pixels as grid pixels
    let scroll = if changed && mode == PathType::Column {
        model.column_strip = Default::default();
        if model.search.is_active() {
            model.search.column_results_id = iced::widget::Id::unique();
            model.search.column_scroll = ScrollWindow::default();
        }
        operation::scrollable::snap_to(
            model.column_strip.id.clone(),
            RelativeOffset::START,
            Animation::Instant,
        )
    } else if changed {
        let (window, id) = match (mode, model.search.is_active()) {
            (PathType::Icon, true) => (
                &mut model.search.icon_scroll,
                model.search.icon_results_id.clone(),
            ),
            (PathType::Icon, false) => (&mut model.icon_scroll, model.icon_id.clone()),
            (_, true) => (&mut model.search.scroll, model.search.results_id.clone()),
            (_, false) => (&mut model.list_scroll, model.list_id.clone()),
        };
        *window = ScrollWindow::default();
        operation::scrollable::snap_to(id, RelativeOffset::START, Animation::Instant)
    } else {
        Task::none()
    };
    // Loads the new view's previews for search results
    let previews = Task::batch([follow_search_preview(model), load_search_previews(model)]);
    if mode == PathType::Column {
        model.directory_columns.clear();
        model.preview_column = None;
        Task::batch([refresh_directory(model), previews, scroll])
    } else {
        let listing = if leaving_columns {
            refresh_directory(model)
        } else {
            Task::none()
        };
        Task::batch([previews, scroll, listing])
    }
}
