use crate::file_systems::entry::FileSystemEntry;
use crate::ui::favorite::sidebar_item::FavoriteSidebarItem;
use crate::ui::host::sidebar_item::HostSidebarItem;
use crate::ui::network::sidebar_item::NetworkSidebarItem;
use crate::ui::trash::sidebar_item::TrashSidebarItem;

#[derive(Debug, Clone)]
pub enum ContextMenuTarget {
    Favorite(FavoriteSidebarItem),
    Host(HostSidebarItem),
    Network(NetworkSidebarItem),
    Trash(TrashSidebarItem),
    Background(FileSystemEntry),
    Entry(FileSystemEntry),
}
