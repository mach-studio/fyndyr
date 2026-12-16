use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::local::FileSystemLocal;
use crate::file_systems::tagged_entries::TaggedEntries;
use crate::message_handlers::listing::refresh_directory;
use crate::ui::confirm_dialog::state::ConfirmDialog;
use crate::ui::sidebar::selection::SidebarSelection;
use crate::ui::trash::sidebar_item::TrashSidebarItem;
use crate::utils::{empty_system_trash, is_trash_empty};
use iced::Task;
use std::sync::Arc;

/// Returns whether writes are blocked while browsing the Trash.
/// Worker path checks additionally protect Favorites and aliases outside this view.
pub fn refuse_ordinary_action(model: &mut Fyndyr) -> bool {
    if !model.is_trash_location() {
        return false;
    }
    model.context_menu_state = None;
    let error = crate::services::trash_protection::protected(model.operation_folder());
    model.toasts.error("Trash is protected", &error);
    true
}

pub fn refresh_trash(item: TrashSidebarItem, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("trash_sidebar_item: {:?}", item);

    model.stop_folder_loads();
    model.file_system = Arc::new(FileSystemLocal::new());
    model.host_ip = "127.0.0.1".to_string();
    model.selected_entries.clear();
    model.anchor_entry = None;
    model.expanded_entries.clear();
    model.directory_columns.clear();
    model.preview_column = None;
    model.select_first_column = None;
    model.rename_state = None;
    model.drag_state = None;
    model.selected_sidebar = SidebarSelection::Trash;

    model.trash_item = TrashSidebarItem::from_path(item.entry.path);
    model.active_entry = model.trash_item.entry.clone();
    model.image_cache.clear();
    model.clear_info_overlays();
    model.search.close();

    refresh_directory(model)
}

pub fn send_to_trash(model: &mut Fyndyr) -> Task<Message> {
    if refuse_ordinary_action(model) {
        return Task::none();
    }
    tracing::trace!("path: '{:?}'", model.active_entry);

    model.context_menu_state = None;

    let items = TaggedEntries::new(
        model.file_system.clone(),
        model.selected_entries.iter().cloned(),
    );
    trash_items(items, model)
}

/// Moves `items` to the Trash; where there is none (remote hosts), asks before deleting for good.
pub fn trash_items(items: TaggedEntries, model: &mut Fyndyr) -> Task<Message> {
    if items.is_empty() {
        return Task::none();
    }
    if !items.fs.is_local() {
        model.confirm_dialog = Some(ConfirmDialog::delete_permanently(items));
        return Task::none();
    }
    crate::message_handlers::mutations::run_mutation("Couldn't move to Trash", model, move || {
        let protection = crate::services::trash_protection::TrashProtection::for_current_user();
        for path in items.paths() {
            protection.check_removal(items.fs.as_ref(), &path)?;
        }
        items.fs.trash(&items.paths())?;
        Ok(crate::message_handlers::mutations::MutationResult::Trashed)
    })
}

/// Handles Empty Trash: asks first (unless `confirm_empty_trash` is off), since it can't be undone. An empty Trash needs no question.
pub fn empty_trash(model: &mut Fyndyr) -> Task<Message> {
    model.context_menu_state = None;
    if model.trash_is_empty && is_trash_empty() {
        return Task::none();
    }
    if model.settings.confirm_empty_trash {
        model.confirm_dialog = Some(ConfirmDialog::empty_trash());
        return Task::none();
    }
    erase_trash(model)
}

/// Empties the system Trash.
pub fn erase_trash(model: &mut Fyndyr) -> Task<Message> {
    crate::message_handlers::mutations::run_mutation("Couldn't empty the Trash", model, move || {
        empty_system_trash().map_err(|e| {
            crate::file_systems::operations::FsError::new(
                crate::file_systems::operations::FsErrorKind::Other,
                &crate::utils::get_os_trash(),
                e.to_string(),
            )
        })?;
        Ok(
            crate::message_handlers::mutations::MutationResult::EmptiedTrash {
                is_empty: is_trash_empty(),
            },
        )
    })
}

pub fn trash_entered(model: &mut Fyndyr) -> Task<Message> {
    model.trash_hover = true;
    Task::none()
}

pub fn trash_exit(model: &mut Fyndyr) -> Task<Message> {
    model.trash_hover = false;
    Task::none()
}

/// Restores whole top-level Trash items using freedesktop metadata, on a worker thread.
pub fn restore_items(paths: Vec<std::path::PathBuf>, model: &mut Fyndyr) -> Task<Message> {
    model.context_menu_state = None;
    if !cfg!(target_os = "linux") || !model.file_system.is_local() || paths.is_empty() {
        return Task::none();
    }
    let trash = crate::services::trash_restore::HomeTrash::for_current_user();
    if paths.iter().any(|path| !trash.is_item(path)) {
        let error = crate::file_systems::operations::FsError::unsupported(
            model.operation_folder(),
            "Restore of nested items or items outside the home Trash",
        );
        model.toasts.error("Couldn't restore", &error);
        return Task::none();
    }
    crate::message_handlers::mutations::run_mutation("Couldn't restore", model, move || {
        let mut restored = Vec::new();
        let mut errors = Vec::new();
        let paths: std::collections::BTreeSet<_> = paths.into_iter().collect();
        for path in paths {
            match trash.restore(&path) {
                Ok(_) => restored.push(path),
                Err(error) => errors.push(error),
            }
        }
        Ok(
            crate::message_handlers::mutations::MutationResult::Restored {
                paths: restored,
                errors,
                is_empty: is_trash_empty(),
            },
        )
    })
}
