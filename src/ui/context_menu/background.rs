use crate::app::message::{InfoMessage, Message};
use crate::file_systems::entry::FileSystemEntry;
use crate::services::operations::folder_stats::results::FolderStatsResults;
use crate::services::sort::state::SortState;
use crate::ui::context_menu::item::ContextMenuItem;
use crate::ui::context_menu::sort_by::sort_by_submenu;
use crate::ui::icons::{GET_FILE_INFO_ICON, NEW_FILE_ICON, NEW_FOLDER_ICON, PASTE_FILE_ICON};
use crate::ui::info::overlay::InfoOverlay;
use crate::ui::path::info::PathInfo;
use crate::ui::path::list::sort_column::EntriesSortColumn;

/// Returns the menu for a folder's empty space. Icon size is set with the footer slider instead, as in Finder.
pub fn background_context_menu(
    entry: &FileSystemEntry,
    sort: &SortState<EntriesSortColumn>,
    can_paste: bool,
) -> Vec<ContextMenuItem> {
    vec![
        ContextMenuItem::Action {
            label: "New Folder".to_string(),
            action: Box::new(Message::NewFolder),
            icon_unicode: Some(NEW_FOLDER_ICON),
            enabled: true,
        },
        ContextMenuItem::Action {
            label: "New File".to_string(),
            action: Box::new(Message::NewFile),
            icon_unicode: Some(NEW_FILE_ICON),
            enabled: true,
        },
        ContextMenuItem::Separator,
        ContextMenuItem::Action {
            label: "Paste".to_string(),
            action: Box::new(Message::PasteItem),
            icon_unicode: Some(PASTE_FILE_ICON),
            enabled: can_paste,
        },
        ContextMenuItem::Separator,
        ContextMenuItem::Action {
            label: "Get Info".to_string(),
            action: Box::new(Message::Info(InfoMessage::Open {
                overlay: InfoOverlay::Path(PathInfo {
                    entry: entry.clone(),
                    stats: FolderStatsResults::default(),
                    trash_details: None,
                }),
            })),
            icon_unicode: Some(GET_FILE_INFO_ICON),
            enabled: true,
        },
        ContextMenuItem::Separator,
        sort_by_submenu(sort),
    ]
}
