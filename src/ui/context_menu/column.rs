use crate::app::message::{InfoMessage, Message};
use crate::file_systems::entry::FileSystemEntry;
use crate::services::operations::folder_stats::results::FolderStatsResults;
use crate::services::rename_target::RenameTarget;
use crate::ui::context_menu::item::ContextMenuItem;
use crate::ui::icons::{
    COMPRESS_FILE_ICON, COPY_FILE_ICON, DUPLICATE_FILE_ICON, GET_FILE_INFO_ICON, OPEN_FILE_ICON,
    PASTE_FILE_ICON, RENAME_FILE_ICON, TRASH_FILE_ICON,
};
use crate::ui::info::overlay::InfoOverlay;
use crate::ui::path::context_menu::compress_label;
use crate::ui::path::info::PathInfo;
use std::collections::HashSet;

pub fn column_context_menu(
    entry: &FileSystemEntry,
    selected: &HashSet<FileSystemEntry>,
    can_paste: bool,
) -> Vec<ContextMenuItem> {
    let mut menu = vec![
        ContextMenuItem::Action {
            label: "Open".to_string(),
            action: Box::new(Message::OpenEntry {
                entry: entry.clone(),
            }),
            icon_unicode: Some(OPEN_FILE_ICON),
            enabled: true,
        },
        ContextMenuItem::Separator,
        ContextMenuItem::Action {
            label: "Move to Trash".to_string(),
            action: Box::new(Message::Trash),
            icon_unicode: Some(TRASH_FILE_ICON),
            enabled: true,
        },
        ContextMenuItem::Separator,
    ];

    if entry.is_dir() {
        menu.push(ContextMenuItem::Action {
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
        });
    }

    menu.push(ContextMenuItem::Action {
        label: "Rename".to_string(),
        action: Box::new(Message::StartRename {
            target: RenameTarget::Path(entry.path.clone()),
        }),
        icon_unicode: Some(RENAME_FILE_ICON),
        enabled: true,
    });
    menu.push(ContextMenuItem::Action {
        label: compress_label(entry, selected),
        action: Box::new(Message::Compress {
            entry: entry.clone(),
        }),
        icon_unicode: Some(COMPRESS_FILE_ICON),
        enabled: true,
    });
    menu.push(ContextMenuItem::Action {
        label: "Duplicate".to_string(),
        action: Box::new(Message::Duplicate),
        icon_unicode: Some(DUPLICATE_FILE_ICON),
        enabled: true,
    });
    menu.push(ContextMenuItem::Separator);
    menu.push(ContextMenuItem::Action {
        label: "Copy".to_string(),
        action: Box::new(Message::CopyItem),
        icon_unicode: Some(COPY_FILE_ICON),
        enabled: true,
    });
    menu.push(ContextMenuItem::Action {
        label: "Paste".to_string(),
        action: Box::new(Message::PasteItem),
        icon_unicode: Some(PASTE_FILE_ICON),
        enabled: can_paste,
    });

    menu
}
