use crate::app::message::{InfoMessage, Message};
use crate::services::operations::folder_stats::results::FolderStatsResults;
use crate::ui::context_menu::item::ContextMenuItem;
use crate::ui::icons::{GET_FILE_INFO_ICON, TRASH_FILE_ICON};
use crate::ui::info::overlay::InfoOverlay;
use crate::ui::trash::info::TrashInfo;
use crate::ui::trash::sidebar_item::TrashSidebarItem;

pub fn trash_context_menu(item: &TrashSidebarItem) -> Vec<ContextMenuItem> {
    vec![
        ContextMenuItem::Action {
            label: "Empty Trash\u{2026}".to_string(),
            action: Box::new(Message::EmptyTrash),
            icon_unicode: Some(TRASH_FILE_ICON),
            enabled: true,
        },
        ContextMenuItem::Separator,
        ContextMenuItem::Action {
            label: "Get Info".to_string(),
            action: Box::new(Message::Info(InfoMessage::Open {
                overlay: InfoOverlay::Trash(TrashInfo {
                    entry: item.entry.clone(),
                    stats: FolderStatsResults::default(),
                }),
            })),
            icon_unicode: Some(GET_FILE_INFO_ICON),
            enabled: true,
        },
    ]
}

/// Disables ordinary file mutations, keeping browsing and read-only tools.
pub fn restrict_file_actions(items: &mut [ContextMenuItem]) {
    for item in items {
        match item {
            ContextMenuItem::Action {
                action, enabled, ..
            } => {
                let allowed = match action.as_ref() {
                    Message::OpenEntry { entry } => entry.is_dir(),
                    Message::Info(_)
                    | Message::CopyItem
                    | Message::SortEntries { .. }
                    | Message::SortEntriesBy { .. } => true,
                    _ => false,
                };
                *enabled = *enabled && allowed;
            }
            ContextMenuItem::SubMenu { items, .. } => restrict_file_actions(items),
            ContextMenuItem::Separator => {}
        }
    }
}

/// Performs no disk I/O while opening the menu; the worker validates metadata again.
pub fn add_restore_action(
    items: &mut Vec<ContextMenuItem>,
    entry: &crate::file_systems::entry::FileSystemEntry,
    selected: &std::collections::HashSet<crate::file_systems::entry::FileSystemEntry>,
) {
    if !cfg!(target_os = "linux") {
        return;
    }
    let trash = crate::services::trash_restore::HomeTrash::for_current_user();
    let mut paths: Vec<_> = if selected.contains(entry) {
        selected.iter().map(|entry| entry.path.clone()).collect()
    } else {
        vec![entry.path.clone()]
    };
    paths.sort();
    let enabled = !paths.is_empty() && paths.iter().all(|path| trash.is_item(path));
    items.insert(0, ContextMenuItem::Separator);
    items.insert(
        0,
        ContextMenuItem::Action {
            label: if paths.len() > 1 {
                "Restore Selected Items"
            } else {
                "Restore"
            }
            .to_string(),
            action: Box::new(Message::RestoreTrash { paths }),
            icon_unicode: None,
            enabled,
        },
    );
}
