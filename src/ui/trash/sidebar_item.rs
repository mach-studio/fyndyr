use crate::file_systems::entry::FileSystemEntry;
use crate::ui::icons::TRASH_FILE_ICON;
use crate::utils::get_os_trash;
use std::fmt::{Debug, Display, Formatter, Result};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct TrashSidebarItem {
    pub label: String,
    pub icon_unicode: char,
    pub entry: FileSystemEntry,
}

impl Default for TrashSidebarItem {
    fn default() -> Self {
        Self::from_path(get_os_trash())
    }
}

impl TrashSidebarItem {
    /// The Trash folder may not exist yet, so it is shown without metadata instead of failing.
    pub fn from_path(trash_dir: PathBuf) -> Self {
        let entry = match trash_dir.metadata() {
            Ok(metadata) => FileSystemEntry::from_local(trash_dir, metadata),
            Err(e) => {
                tracing::trace!("trash folder {} unavailable: {}", trash_dir.display(), e);
                FileSystemEntry::new(trash_dir, None)
            }
        };

        Self {
            label: "Trash".to_string(),
            icon_unicode: TRASH_FILE_ICON,
            entry,
        }
    }
}

impl Display for TrashSidebarItem {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        write!(f, "{}", self.label)
    }
}
