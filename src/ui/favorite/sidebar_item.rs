use crate::file_systems::entry::FileSystemEntry;
use crate::ui::icons::HOME_ICON;
use crate::utils::home_or_root;
use std::fmt::{Debug, Display, Formatter, Result};

#[derive(Clone, Debug)]
pub struct FavoriteSidebarItem {
    pub label: String,
    pub icon_unicode: char,
    pub entry: FileSystemEntry,
}

impl Default for FavoriteSidebarItem {
    fn default() -> Self {
        let home_dir = home_or_root();
        let entry = match std::fs::metadata(&home_dir) {
            Ok(metadata) => FileSystemEntry::from_local(home_dir, metadata),
            Err(_) => FileSystemEntry {
                path: home_dir,
                metadata: None,
            },
        };
        Self {
            label: "Home".to_string(),
            icon_unicode: HOME_ICON,
            entry,
        }
    }
}

impl Display for FavoriteSidebarItem {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        write!(f, "{} {}", self.label, self.entry.path.display())
    }
}

impl Eq for FavoriteSidebarItem {}
impl PartialEq for FavoriteSidebarItem {
    fn eq(&self, other: &Self) -> bool {
        self.entry.path == other.entry.path
    }
}
