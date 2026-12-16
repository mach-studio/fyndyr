use crate::ui::favorite::sidebar_item::FavoriteSidebarItem;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq)]
pub enum RenameTarget {
    FavoriteSidebarItem(FavoriteSidebarItem),
    Path(PathBuf),
}

impl RenameTarget {
    /// Returns whether this is the rename of `path`, without copying the path.
    pub fn is_path(&self, path: &std::path::Path) -> bool {
        matches!(self, RenameTarget::Path(target) if target == path)
    }

    /// Returns whether this is the rename of the favorite `item`.
    pub fn is_favorite(&self, item: &FavoriteSidebarItem) -> bool {
        matches!(self, RenameTarget::FavoriteSidebarItem(target) if target == item)
    }
}

/// Returns where `path` is after `old` is renamed to `new`, or `None` if the rename didn't affect it.
pub fn renamed_path(
    path: &std::path::Path,
    old: &std::path::Path,
    new: &std::path::Path,
) -> Option<PathBuf> {
    path.strip_prefix(old).ok().map(|rest| {
        if rest.as_os_str().is_empty() {
            new.to_path_buf()
        } else {
            new.join(rest)
        }
    })
}

/// Moves `path` along with a rename, if the rename affected it.
pub fn follow_rename(path: &mut PathBuf, old: &std::path::Path, new: &std::path::Path) {
    if let Some(moved) = renamed_path(path, old, new) {
        *path = moved;
    }
}
