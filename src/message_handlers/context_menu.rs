use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::ui::context_menu::background::background_context_menu;
use crate::ui::context_menu::column::column_context_menu;
use crate::ui::context_menu::state::ContextMenuState;
use crate::ui::context_menu::target::ContextMenuTarget;
use crate::ui::favorite::context_menu::favorite_context_menu;
use crate::ui::host::context_menu::host_context_menu;
use crate::ui::network::context_menu::network_context_menu;
use crate::ui::path::context_menu::path_context_menu;
use crate::ui::path::path_type::PathType;
use crate::ui::trash::context_menu::trash_context_menu;
use iced::Task;

/// Opens a context menu for the given target.
pub fn open_context_menu(target: ContextMenuTarget, model: &mut Fyndyr) -> Task<Message> {
    if let ContextMenuTarget::Entry(entry) = &target {
        select_for_context_menu(entry, model);
    }
    // The empty space of a column works in that column's folder, without changing the columns
    model.context_menu_folder = match &target {
        ContextMenuTarget::Background(entry)
            if model.path_type == PathType::Column && !model.search.is_active() =>
        {
            Some(entry.path.clone())
        }
        _ => None,
    };
    let protected = model.file_system.is_local()
        && match &target {
            ContextMenuTarget::Entry(entry) | ContextMenuTarget::Background(entry) => {
                model.is_trash_location()
                    || crate::services::trash_protection::TrashProtection::for_current_user()
                        .contains(&entry.path)
            }
            _ => false,
        };
    let can_paste = model
        .clipboard
        .as_ref()
        .is_some_and(|items| !items.is_empty());
    let mut items = match &target {
        ContextMenuTarget::Favorite(item) => favorite_context_menu(item),
        ContextMenuTarget::Host(item) => host_context_menu(item),
        ContextMenuTarget::Network(item) => network_context_menu(item),
        ContextMenuTarget::Trash(item) => trash_context_menu(item),
        ContextMenuTarget::Background(entry) => {
            background_context_menu(entry, &model.sort_entry_state, can_paste)
        }
        ContextMenuTarget::Entry(entry) => {
            if model.path_type == PathType::Column && !protected {
                column_context_menu(entry, &model.selected_entries, can_paste)
            } else {
                path_context_menu(entry, &model.selected_entries, can_paste)
            }
        }
    };

    if protected {
        crate::ui::trash::context_menu::restrict_file_actions(&mut items);
        if let ContextMenuTarget::Entry(entry) = &target {
            crate::ui::trash::context_menu::add_restore_action(
                &mut items,
                entry,
                &model.selected_entries,
            );
        }
    }
    model.context_menu_state = Some(ContextMenuState {
        position: model.cursor_position,
        items,
        active_submenu: None,
    });

    Task::none()
}

/// As in Finder: right-clicking an item outside the selection selects only it, so actions apply to it;
/// right-clicking inside a selection keeps it. Nothing is opened or navigated.
pub fn select_for_context_menu(entry: &FileSystemEntry, model: &mut Fyndyr) {
    if model.selected_entries.contains(entry) {
        return;
    }
    model.selected_entries.clear();
    model.selected_entries.insert(entry.clone());
    model.anchor_entry = Some(entry.clone());
    model.narrow_selection_to = None;
}

/// Opens the context sub-menu at the given index.
pub fn open_context_sub_menu(index: usize, model: &mut Fyndyr) -> Task<Message> {
    if let Some(menu) = &mut model.context_menu_state {
        menu.active_submenu = Some(index);
    };
    Task::none()
}

/// Closes the open sub-menu, leaving the menu open.
pub fn close_context_sub_menu(model: &mut Fyndyr) -> Task<Message> {
    if let Some(menu) = &mut model.context_menu_state {
        menu.active_submenu = None;
    };
    Task::none()
}

/// Closes any open context menu.
pub fn close_context_menu(model: &mut Fyndyr) -> Task<Message> {
    model.context_menu_state = None;
    model.context_menu_folder = None;
    model.context_menu_action_pending = false;
    Task::none()
}

/// Handles a chosen context menu item: closes the menu first, then runs the action.
pub fn context_menu_action(action: Message, model: &mut Fyndyr) -> Task<Message> {
    // The menu's folder stays until the action has run: New Folder, New File and Paste read it via `operation_folder`
    model.context_menu_state = None;
    // The action arrives next as its own message, which clears the folder (`update`)
    model.context_menu_action_pending = model.context_menu_folder.is_some();
    Task::done(action)
}
