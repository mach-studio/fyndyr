use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::services::persistence::sidebar::save_favorites;
use crate::ui::favorite::sidebar_item::FavoriteSidebarItem;
use crate::ui::icons::ENTRY_FAVORITE_ICON;
use crate::ui::sidebar::selection::SidebarSelection;
use iced::Task;

/// Adds the folders among `entries` as favorites at the drag point (`favorite_drop_index`, or the end), keeping the selection.
pub fn add_entries_to_sidebar(entries: Vec<FileSystemEntry>, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!(
        "adding entries {:?} to sidebar at {:?}",
        entries,
        model.favorite_drop_index
    );

    let new_items: Vec<FavoriteSidebarItem> = entries
        .into_iter()
        .filter(|e| e.is_dir())
        .filter(|e| !model.favorites.iter().any(|item| item.entry.path == e.path))
        .map(|entry| FavoriteSidebarItem {
            label: entry.name().into_owned(),
            icon_unicode: ENTRY_FAVORITE_ICON,
            entry,
        })
        .collect();

    if !new_items.is_empty() {
        let len = model.favorites.len();
        let index = model.favorite_drop_index.unwrap_or(len).min(len);
        let added = new_items.len();

        model.favorites.splice(index..index, new_items);
        if let SidebarSelection::Favorite(selected) = model.selected_sidebar {
            if selected >= index {
                model.selected_sidebar = SidebarSelection::Favorite(selected + added);
            }
        }
        save_favorites(model);
    }

    model.drag_state = None;
    model.favorite_drop_index = None;

    Task::none()
}
