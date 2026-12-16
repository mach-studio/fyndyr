use crate::app::message::{InfoMessage, Message};
use crate::services::operations::folder_stats::results::FolderStatsResults;
use crate::services::rename_target::RenameTarget;
use crate::ui::context_menu::item::ContextMenuItem;
use crate::ui::favorite::info::FavoriteInfo;
use crate::ui::favorite::sidebar_item::FavoriteSidebarItem;
use crate::ui::icons::{GET_FILE_INFO_ICON, RENAME_FILE_ICON, TRASH_FILE_ICON};
use crate::ui::info::overlay::InfoOverlay;

pub fn favorite_context_menu(item: &FavoriteSidebarItem) -> Vec<ContextMenuItem> {
    vec![
        ContextMenuItem::Action {
            label: "Remove from Sidebar".to_string(),
            action: Box::new(Message::RemoveFavorite { item: item.clone() }),
            icon_unicode: Some(TRASH_FILE_ICON),
            enabled: true,
        },
        ContextMenuItem::Action {
            label: "Rename".to_string(),
            action: Box::new(Message::StartRename {
                target: RenameTarget::FavoriteSidebarItem(item.clone()),
            }),
            icon_unicode: Some(RENAME_FILE_ICON),
            enabled: true,
        },
        ContextMenuItem::Separator,
        ContextMenuItem::Action {
            label: "Get Info".to_string(),
            action: Box::new(Message::Info(InfoMessage::Open {
                overlay: InfoOverlay::Favorite(FavoriteInfo {
                    label: item.label.clone(),
                    entry: item.entry.clone(),
                    stats: FolderStatsResults::default(),
                }),
            })),
            icon_unicode: Some(GET_FILE_INFO_ICON),
            enabled: true,
        },
    ]
}
