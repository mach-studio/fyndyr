use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::message_handlers::authentication::{
    close_login_dialog, connect_host, login_to_host, update_login_password, update_login_username,
};
use crate::message_handlers::cache::{cache_load_failed, cache_loaded, image_preview_failed};
use crate::message_handlers::context_menu::{
    close_context_menu, close_context_sub_menu, context_menu_action, open_context_menu,
    open_context_sub_menu,
};
use crate::message_handlers::disk::update_disk;
use crate::message_handlers::drop::{
    autoscroll, list_drag_moved, list_released, path_segment_released, trash_released,
};
use crate::message_handlers::entry::{
    cancel_rename, commit_rename, compress, copy_item, duplicate, entry_pressed, entry_released,
    new_file, new_folder, open_entry, paste_item, rename_changed, sort_entries, sort_entries_by,
    start_column_resize, start_list_column_resize, start_rename, toggle_expanded,
};
use crate::message_handlers::favorite::{
    favorite_drag_moved, favorite_gap_hovered, favorite_gap_released, favorite_pressed,
    favorite_released, favorites_drag_exited, remove_favorite,
};
use crate::message_handlers::host::{
    connection_result, host_drives_loaded, open_drive, refresh_host, remove_remote_host,
    select_drive,
};
use crate::message_handlers::hover::hover;
use crate::message_handlers::info::update_info;
use crate::message_handlers::jobs::update_jobs;
use crate::message_handlers::listing::{column_listed, folder_listed};
use crate::message_handlers::navigation::{go_back, go_forward, open_path, toggle_favorite_type};
use crate::message_handlers::network::{
    network_device_found, network_discovery, network_discovery_complete, refresh_network,
    sort_devices, start_network_column_resize,
};
use crate::message_handlers::notices::{
    confirm_dialog_accepted, confirm_dialog_cancelled, dismiss_toast,
};
use crate::message_handlers::search::update_search;
use crate::message_handlers::shared::available_space_loaded;
use crate::message_handlers::trash::{empty_trash, refresh_trash, send_to_trash};
use crate::message_handlers::window::{
    not_implemented, set_icon_size, step_icon_size, table_scrolled, window_resized,
};
use crate::services::persistence::layout::remember_layout;
use crate::ui::events::handle_event;
use iced::Task;

/// Handles a message and updates the model.
pub fn update(model: &mut Fyndyr, message: Message) -> Task<Message> {
    if model.shutdown.is_active() {
        if let Message::Event {
            event: iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. }),
        } = &message
        {
            // Stacked alert: Return runs the top (default) button; Escape and Cmd/Ctrl+. run Cancel. Cancel Jobs is click only.
            if crate::ui::events::cancels_alert(key, *modifiers) {
                return crate::message_handlers::shutdown::update_shutdown(
                    crate::app::message::ShutdownMessage::KeepOpen,
                    model,
                );
            }
            if key == &iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
                && modifiers.is_empty()
                && model.shutdown.phase == crate::services::shutdown::ShutdownPhase::Confirming
            {
                return crate::message_handlers::shutdown::update_shutdown(
                    crate::app::message::ShutdownMessage::Wait,
                    model,
                );
            }
        }
        if !crate::message_handlers::shutdown::allowed_while_quitting(&message) {
            return Task::none();
        }
    }
    // Back/forward replay history, and removing a host erases its places; neither adds a history step
    let replay = matches!(
        &message,
        Message::GoBack | Message::GoForward | Message::RemoveRemoteHost { .. }
    );
    let before = crate::services::forward_history::Location::of(model);
    let refresh_folder_icons = matches!(
        &message,
        Message::FolderListed { .. }
            | Message::ColumnListed { .. }
            | Message::FolderIconsLoaded { .. }
            | Message::TableScrolled { .. }
            | Message::WindowResized { .. }
            | Message::TogglePathType { .. }
            | Message::SetIconSize { .. }
            | Message::StepIconSize { .. }
            | Message::Search(_)
            | Message::Info(_)
            | Message::Shutdown(_)
            | Message::Event {
                event: iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { .. })
            }
    );
    let listing = matches!(
        &message,
        Message::FolderListed { .. } | Message::ColumnListed { .. }
    );
    // Only the message right after ContextMenuAction is the menu item's action and may use the menu's folder
    let menu_action = std::mem::take(&mut model.context_menu_action_pending);
    let task = handle_message(model, message);
    if menu_action {
        model.context_menu_folder = None;
    }
    crate::message_handlers::folder_icons::synchronize(model);
    let folder_icons = if refresh_folder_icons {
        crate::message_handlers::folder_icons::load(model)
    } else {
        Task::none()
    };
    if !replay {
        let after = crate::services::forward_history::Location::of(model);
        model.forward_history.record(before.clone(), &after);
        // A listing that walked up from a missing folder must not leave it on Back
        if listing {
            model
                .forward_history
                .forget_missing_after_listing(&before, &after);
        }
    }

    remember_layout(model);
    Task::batch([
        task,
        crate::message_handlers::shutdown::finish_if_ready(model),
        folder_icons,
        crate::message_handlers::icon_rasters::load(model),
    ])
}

fn handle_message(model: &mut Fyndyr, message: Message) -> Task<Message> {
    match message {
        Message::MutationFinished {
            id,
            title,
            context,
            result,
        } => {
            crate::message_handlers::mutations::mutation_finished(id, title, context, result, model)
        }

        Message::FavoritePressed { index } => favorite_pressed(index, model),
        Message::FavoriteReleased { index } => favorite_released(index, model),
        Message::FavoriteDragMoved { index, y } => favorite_drag_moved(index, y, model),
        Message::FavoriteGapHovered { index } => favorite_gap_hovered(index, model),
        Message::FavoriteGapReleased { index } => favorite_gap_released(index, model),
        Message::FavoritesDragExited => favorites_drag_exited(model),
        Message::RemoveFavorite { item } => remove_favorite(item, model),
        Message::RemoveRemoteHost { item } => remove_remote_host(item, model),

        Message::EntryPressed { entry } => entry_pressed(entry, model),
        Message::EntryReleased { entry } => entry_released(entry, model),
        Message::ListReleased => list_released(model),
        Message::ListDragMoved { y } => list_drag_moved(y, model),
        Message::AutoScroll => autoscroll(model),
        Message::TrashReleased => trash_released(model),
        Message::PathSegmentReleased { path } => path_segment_released(path, model),
        Message::OpenEntry { entry } => open_entry(entry, model),
        Message::NewFile => new_file(model),
        Message::NewFolder => new_folder(model),
        Message::NewWindow => crate::message_handlers::window::open_new_window(model),
        Message::CopyItem => copy_item(model),
        Message::PasteItem => paste_item(model),
        Message::Duplicate => duplicate(model),
        Message::Compress { entry } => compress(entry, model),
        Message::ToggleExpanded { entry } => toggle_expanded(entry, model),
        Message::ColumnEntryPressed { index, entry } => {
            crate::message_handlers::columns::entry_pressed(index, entry, model)
        }
        Message::StartListColumnResize { column } => start_list_column_resize(column, model),
        Message::StartColumnResize { index } => start_column_resize(index, model),
        Message::StartSidebarResize => {
            model.sidebar_width.start_resize(model.cursor_position.x);
            Task::none()
        }

        Message::RefreshHost { host } => refresh_host(host, model),
        Message::HostDrivesLoaded {
            generation,
            ip,
            drives,
        } => host_drives_loaded(generation, ip, drives, model),
        Message::SelectDrive { drive } => select_drive(drive, model),
        Message::OpenDrive { drive } => open_drive(drive, model),
        Message::Disk(message) => update_disk(message, model),

        Message::RefreshNetwork => refresh_network(model),
        Message::NetworkDiscovery => network_discovery(model),
        Message::NetworkDiscoveryComplete { generation } => {
            network_discovery_complete(generation, model)
        }
        Message::NetworkDeviceFound { generation, device } => {
            network_device_found(generation, device, model)
        }
        Message::StartNetworkColumnResize { column } => start_network_column_resize(column, model),

        Message::RefreshTrash { item } => refresh_trash(item, model),
        Message::Trash => send_to_trash(model),
        Message::EmptyTrash => empty_trash(model),
        Message::RestoreTrash { paths } => {
            crate::message_handlers::trash::restore_items(paths, model)
        }

        Message::TableScrolled { table, window } => table_scrolled(table, window, model),
        Message::ColumnScrolled { id, window } => {
            crate::message_handlers::columns::column_scrolled(id, window, model)
        }
        Message::ColumnStripScrolled { id, offset, width } => {
            crate::message_handlers::columns::strip_scrolled(id, offset, width, model)
        }
        Message::ColumnDragMoved { id, y } => {
            crate::message_handlers::columns::drag_moved(id, y, model)
        }
        Message::ColumnReleased { id } => crate::message_handlers::columns::released(id, model),

        Message::Hover { target, event } => hover(target, event, model),

        Message::ConnectHost => connect_host(model),
        Message::UpdateLoginUsername { username } => update_login_username(username, model),
        Message::UpdateLoginPassword { password } => {
            update_login_password(password.into_inner(), model)
        }
        Message::ConnectionResult {
            host,
            attempt,
            result,
        } => connection_result(host, attempt, result, model),

        Message::StartRename { target } => start_rename(target, model),
        Message::RenameChanged { text } => rename_changed(text, model),
        Message::CommitRename => commit_rename(model),
        Message::CancelRename => cancel_rename(model),

        Message::Job(message) => update_jobs(message, model),

        Message::DismissToast { id } => dismiss_toast(id, model),
        Message::ConfirmDialogAccepted => confirm_dialog_accepted(model),
        Message::ConfirmDialogCancelled => confirm_dialog_cancelled(model),

        Message::LoginToHost { host } => login_to_host(host, model),
        Message::CloseLoginDialog => close_login_dialog(model),

        Message::Info(message) => update_info(message, model),

        Message::OpenContextMenu { target } => open_context_menu(target, model),
        Message::OpenContextSubMenu { index } => open_context_sub_menu(index, model),
        Message::CloseContextSubMenu => close_context_sub_menu(model),
        Message::CloseContextMenu => close_context_menu(model),
        Message::ContextMenuAction { action } => context_menu_action(*action, model),

        Message::SortEntries { column } => sort_entries(column, model),
        Message::SortEntriesBy { column } => sort_entries_by(column, model),
        Message::SortDevices { column } => sort_devices(column, model),

        Message::SetIconSize { size } => set_icon_size(size, model),
        Message::StepIconSize { bigger } => step_icon_size(bigger, model),

        Message::IconRastersLoaded { slot, icons } => {
            crate::message_handlers::icon_rasters::loaded(slot, icons, model);
            Task::none()
        }
        Message::WindowScaleKnown { factor } => {
            model.icon_rasters.set_window_scale(factor);
            Task::none()
        }
        Message::FolderIconsLoaded { epoch, results } => {
            crate::message_handlers::folder_icons::loaded(epoch, results, model)
        }

        Message::GoBack => go_back(model),
        Message::GoForward => go_forward(model),
        Message::GoUp => crate::message_handlers::navigation::go_up(model),
        Message::ToggleSidebar => {
            model.sidebar_width.toggle();
            Task::none()
        }
        Message::OpenPath { path } => open_path(path, model),
        Message::FolderListed {
            generation,
            path,
            result,
        } => folder_listed(generation, path, result, model),
        Message::ColumnListed {
            generation,
            path,
            result,
        } => column_listed(generation, path, result, model),
        Message::AvailableSpaceLoaded { path, bytes } => available_space_loaded(path, bytes, model),
        Message::TogglePathType { mode } => toggle_favorite_type(mode, model),

        Message::Search(message) => update_search(message, model),

        Message::CacheLoaded { load } => cache_loaded(load, model),
        Message::CacheLoadFailed { kind, error } => cache_load_failed(kind, error, model),
        Message::ImagePreviewFailed { path, error } => image_preview_failed(path, error, model),

        Message::Event { event } => handle_event(model, event),
        Message::WindowResized { size } => window_resized(size, model),
        Message::ExitProgram => crate::message_handlers::shutdown::request_quit(model),
        Message::Shutdown(choice) => {
            crate::message_handlers::shutdown::update_shutdown(choice, model)
        }

        Message::OpenAbout => {
            model.about_open = true;
            Task::none()
        }
        Message::CloseAbout => {
            model.about_open = false;
            Task::none()
        }

        Message::NotImplemented { free_text } => not_implemented(free_text, model),
    }
}
