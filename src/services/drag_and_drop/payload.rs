use crate::file_systems::tagged_entries::TaggedEntries;
use crate::ui::favorite::sidebar_item::FavoriteSidebarItem;

/// What can be dragged and dropped.
#[derive(Clone, Debug)]
pub enum DragPayload {
    /// Files and folders, with the file system they are on.
    Entries { items: TaggedEntries },
    FavoriteSidebarItem {
        item: FavoriteSidebarItem,
        source_index: usize,
    },
}
