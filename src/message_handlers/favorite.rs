use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::local::FileSystemLocal;
use crate::message_handlers::drop::{accepts_drop, dragged_items, drop_into};
use crate::message_handlers::listing::refresh_directory;
use crate::services::drag_and_drop::payload::DragPayload;
use crate::services::drag_and_drop::rules::{
    favorite_drop, favorite_gap_while_into, move_item, FavoriteDrop,
};
use crate::services::drag_and_drop::shared::drag_pressed;
use crate::services::drag_and_drop::state::DragState;
use crate::services::persistence::sidebar::save_favorites;
use crate::ui::drag_and_drop::entry::add_entries_to_sidebar;
use crate::ui::drag_and_drop::favorite::drag_into_drop_zone;
use crate::ui::favorite::sidebar_content::FAVORITE_ITEM_HEIGHT;
use crate::ui::favorite::sidebar_item::FavoriteSidebarItem;
use crate::ui::sidebar::selection::SidebarSelection;
use iced::Task;
use std::sync::Arc;

pub fn favorite_pressed(index: usize, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("favorite index: {}", index);

    // Opens on release, so pressing to drag doesn't leave the folder
    model.mouse_button_down = true;
    model.favorite_drop_index = None;
    model.favorite_gap = None;

    match drag_pressed(
        DragPayload::FavoriteSidebarItem {
            item: model.favorites[index].clone(),
            source_index: index,
        },
        model,
    ) {
        Ok(drag_state) => {
            tracing::trace!("favorite pressed drag state: {:?}", drag_state);
            model.drag_state = Some(drag_state);
        }
        Err(e) => {
            tracing::error!("Caught an error setting drag state: {:#?}", e);
            model.drag_state = None;
        }
    }

    Task::none()
}

/// Opens the favorite's folder.
pub fn open_favorite(index: usize, model: &mut Fyndyr) -> Task<Message> {
    model.selected_sidebar = SidebarSelection::Favorite(index);
    model.active_entry = model.favorites[index].entry.clone();
    model.file_system = Arc::new(FileSystemLocal::new());
    model.host_ip = "127.0.0.1".to_string();

    model.selected_entries.clear();
    model.expanded_entries.clear();
    model.directory_columns.clear();
    model.preview_column = None;
    model.rename_state = None;
    model.clear_info_overlays();
    model.search.close();

    refresh_directory(model)
}

pub fn favorite_released(index: usize, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!(
        "drop drag_state: {:?} at {:?} from {:?}",
        model.drag_state,
        index,
        model.favorite_drop_index
    );

    let drag = model.drag_state.take();
    let insert_at = model.favorite_drop_index.unwrap_or(index + 1);
    let into_folder = model.favorite_drop_into.take() == Some(index);
    model.favorite_hover_index = None;
    model.mouse_button_down = false;

    let task = match drag {
        Some(DragState::Active { payload, .. }) => match payload {
            DragPayload::FavoriteSidebarItem { source_index, .. } => {
                reorder_favorites(source_index, insert_at, model);
                Task::none()
            }
            DragPayload::Entries { items } => {
                if into_folder && index < model.favorites.len() {
                    let folder = model.favorites[index].entry.path.clone();
                    drop_into(items, folder, model)
                } else if items.fs.is_local() {
                    // Only local favorites
                    model.favorite_drop_index = Some(insert_at);
                    add_entries_to_sidebar(items.entries, model)
                } else {
                    Task::none()
                }
            }
        },

        Some(DragState::Pending {
            payload: DragPayload::FavoriteSidebarItem { source_index, .. },
            ..
        }) if source_index == index && index < model.favorites.len() => open_favorite(index, model),
        _ => Task::none(),
    };

    model.favorite_drop_index = None;
    model.favorite_gap = None;
    task
}

pub fn remove_favorite(item: FavoriteSidebarItem, model: &mut Fyndyr) -> Task<Message> {
    tracing::debug!("favorite_sidebar_item: {:?}", item);

    model.favorites.retain(|f| f.entry.path != item.entry.path);
    model.context_menu_state = None;
    save_favorites(model);

    Task::none()
}

/// Moves the favorite at `source_index` to `insert_at` (0 is before the first), keeping the selected favorite selected.
fn reorder_favorites(source_index: usize, insert_at: usize, model: &mut Fyndyr) {
    tracing::trace!("favorite from: {} to {}", source_index, insert_at);

    let mut order: Vec<usize> = (0..model.favorites.len()).collect();
    if move_item(&mut model.favorites, source_index, insert_at).is_none() {
        return;
    }
    move_item(&mut order, source_index, insert_at);
    if let SidebarSelection::Favorite(selected) = model.selected_sidebar {
        if let Some(now) = order.iter().position(|&was| was == selected) {
            model.selected_sidebar = SidebarSelection::Favorite(now);
        }
    }
    save_favorites(model);
}

pub fn favorite_entered(index: usize, model: &mut Fyndyr) -> Task<Message> {
    if !matches!(model.drag_state, Some(DragState::Active { .. })) {
        model.favorite_hover_index = Some(index);
    }
    Task::none()
}

/// Handles drag movement over favorite `index`: files and folders over its middle go into its folder, anything else lands beside it.
pub fn favorite_drag_moved(index: usize, y: f32, model: &mut Fyndyr) -> Task<Message> {
    if !matches!(model.drag_state, Some(DragState::Active { .. })) {
        return Task::none();
    }
    let into_folder = index < model.favorites.len()
        && dragged_items(model).is_some_and(|items| items.fs.is_local())
        && accepts_drop(&model.favorites[index].entry.path, model);
    match favorite_drop(index, y, FAVORITE_ITEM_HEIGHT, into_folder) {
        FavoriteDrop::Into => {
            model.favorite_drop_into = Some(index);
            model.favorite_drop_index = None;
            model.favorite_gap = favorite_gap_while_into(model.favorite_gap, index);
            Task::none()
        }
        FavoriteDrop::Insert(insert_at) => {
            model.favorite_drop_into = None;
            drag_into_drop_zone(insert_at, model)
        }
    }
}

pub fn favorite_exit(index: usize, model: &mut Fyndyr) -> Task<Message> {
    // Leaves the insertion point to the next favorite or gap under the pointer; clearing it here would close the open gap
    if model.favorite_hover_index == Some(index) {
        model.favorite_hover_index = None;
    }
    if model.favorite_drop_into == Some(index) {
        model.favorite_drop_into = None;
    }

    Task::none()
}

/// Handles the pointer entering the gap before favorite `index` while dragging: the insertion point.
pub fn favorite_gap_hovered(index: usize, model: &mut Fyndyr) -> Task<Message> {
    if !matches!(model.drag_state, Some(DragState::Active { .. })) {
        return Task::none();
    }
    model.favorite_drop_into = None;
    drag_into_drop_zone(index.min(model.favorites.len()), model)
}

/// Handles a release in the gap before favorite `index`: inserts there.
pub fn favorite_gap_released(index: usize, model: &mut Fyndyr) -> Task<Message> {
    if !matches!(model.drag_state, Some(DragState::Active { .. })) {
        return Task::none();
    }
    let index = index.min(model.favorites.len());
    model.favorite_drop_index = Some(index);
    model.favorite_drop_into = None;
    favorite_released(index.saturating_sub(1), model)
}

/// Handles the pointer leaving the favorites while dragging.
pub fn favorites_drag_exited(model: &mut Fyndyr) -> Task<Message> {
    model.favorite_drop_index = None;
    model.favorite_drop_into = None;
    model.favorite_gap = None;
    Task::none()
}
