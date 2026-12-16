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
use crate::ui::path::info::PathInfo;
use crate::utils::with_commas;
use std::collections::HashSet;

/// Longest name shown in "Compress “…”".
const COMPRESS_LABEL_MAX_CHARS: usize = 30;

/// Returns "Compress “notes.txt”" for one item, or "Compress 3 Items" for a larger selection including `entry`.
pub fn compress_label(entry: &FileSystemEntry, selected: &HashSet<FileSystemEntry>) -> String {
    if selected.len() > 1 && selected.contains(entry) {
        return format!("Compress {} Items", with_commas(selected.len() as u64));
    }
    let name = entry
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = if name.chars().count() > COMPRESS_LABEL_MAX_CHARS {
        let mut short: String = name.chars().take(COMPRESS_LABEL_MAX_CHARS - 1).collect();
        short.push('\u{2026}');
        short
    } else {
        name
    };
    format!("Compress \u{201c}{name}\u{201d}")
}

/// Returns the item menu, in Finder's groups. Paste stays visible but dimmed when the clipboard is empty.
pub fn path_context_menu(
    entry: &FileSystemEntry,
    selected: &HashSet<FileSystemEntry>,
    can_paste: bool,
) -> Vec<ContextMenuItem> {
    vec![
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
        ContextMenuItem::Action {
            label: "Rename".to_string(),
            action: Box::new(Message::StartRename {
                target: RenameTarget::Path(entry.path.clone()),
            }),
            icon_unicode: Some(RENAME_FILE_ICON),
            enabled: true,
        },
        ContextMenuItem::Action {
            label: compress_label(entry, selected),
            action: Box::new(Message::Compress {
                entry: entry.clone(),
            }),
            icon_unicode: Some(COMPRESS_FILE_ICON),
            enabled: true,
        },
        ContextMenuItem::Action {
            label: "Duplicate".to_string(),
            action: Box::new(Message::Duplicate),
            icon_unicode: Some(DUPLICATE_FILE_ICON),
            enabled: true,
        },
        ContextMenuItem::Separator,
        ContextMenuItem::Action {
            label: "Copy".to_string(),
            action: Box::new(Message::CopyItem),
            icon_unicode: Some(COPY_FILE_ICON),
            enabled: true,
        },
        ContextMenuItem::Action {
            label: "Paste".to_string(),
            action: Box::new(Message::PasteItem),
            icon_unicode: Some(PASTE_FILE_ICON),
            enabled: can_paste,
        },
    ]
}
