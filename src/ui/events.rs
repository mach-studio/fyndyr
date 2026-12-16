use crate::app::message::{DiskMessage, InfoMessage, Message, SearchMessage};
use crate::app::model::Fyndyr;
use crate::message_handlers::entry::{
    collapse_current_folder, collapse_selected_folders, expand_current_folder,
    expand_selected_folders,
};
use crate::message_handlers::host::{
    host_view_has_drives, open_selected_drive, step_drive, DriveStep,
};
use crate::message_handlers::info::selection_info;
use crate::message_handlers::paging::{page_scroll, PageScroll};
use crate::message_handlers::search::{follow_search_preview, search_now};
use crate::services::drag_and_drop::shared::{cancel_drag, drag_moved};
use crate::services::drag_and_drop::state::DragState;
use crate::services::rename_target::RenameTarget;
use crate::ui::path::column::directory_column::{
    remember_column_width, MAX_COLUMN_WIDTH, MIN_COLUMN_WIDTH,
};
use crate::ui::path::path_type::PathType;
use crate::ui::selection::{
    deselect_all, handle_navigation, primary_selected, select_all, sole_selected,
    NavigationDirection,
};
use crate::ui::sidebar::selection::SidebarSelection;
use iced::keyboard::key::Named::{
    ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Backspace, Delete, Enter, Escape, F2,
};
use iced::keyboard::key::Physical;
use iced::keyboard::Event::{KeyPressed, ModifiersChanged};
use iced::keyboard::Key::{Character, Named};
use iced::keyboard::{Key, Modifiers};
use iced::mouse::Button::Left;
use iced::mouse::Event::{ButtonPressed, ButtonReleased, CursorLeft, CursorMoved};
use iced::window::Event::{Focused, Rescaled, Unfocused};
use iced::Event::{Keyboard, Mouse, Window};
use iced::Task;

pub fn handle_event(model: &mut Fyndyr, event: iced::Event) -> Task<Message> {
    match event {
        Mouse(ButtonPressed(Left)) => {
            tracing::trace!("Mouse Left ButtonPressed event");
            // A click unfocuses the search field, so the next Return can rename
            model.search.focused = false;

            Task::none()
        }
        Mouse(CursorMoved { position }) => {
            model.cursor_position = position;

            if let Some(resize) = &model.column_resize_state {
                let column_index = resize.column_index;
                let start_x = resize.start_x;
                let start_width = resize.start_width;
                let delta = position.x - start_x;
                let new_width = (start_width + delta).clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH);

                if let Some(column) = model.directory_columns.get_mut(column_index) {
                    column.width = new_width;
                }
                // Columns opened at this position later use the same width
                remember_column_width(&mut model.column_view_widths, column_index, new_width);

                return Task::none();
            }

            if model.list_column_widths.resize_to(position.x)
                || model.network_column_widths.resize_to(position.x)
                || model.sidebar_width.resize_to(position.x)
            {
                return Task::none();
            }

            if model.mouse_button_down {
                drag_moved(position, model);
            }

            Task::none()
        }
        Mouse(ButtonReleased(Left)) => {
            // Rows and favorites under the pointer already handled a drop or click
            cancel_drag(model);
            model.mouse_button_down = false;
            model.column_resize_state = None;
            model.list_column_widths.end_resize();
            model.network_column_widths.end_resize();
            model.sidebar_width.end_resize();
            Task::none()
        }

        // The release may never come once the pointer leaves the window
        Mouse(CursorLeft) => {
            cancel_drag(model);
            model.mouse_button_down = false;
            Task::none()
        }
        Window(Rescaled(factor)) => {
            model.icon_rasters.set_window_scale(factor);
            Task::none()
        }
        Window(Focused) => {
            model.window_focused = true;
            Task::none()
        }
        Window(Unfocused) => {
            model.window_focused = false;
            // Releases while unfocused aren't reported, so modifiers could stay "held".
            // Keys still down are reported again on focus.
            model.active_modifiers = Modifiers::default();
            cancel_drag(model);
            model.mouse_button_down = false;
            Task::none()
        }

        Keyboard(ModifiersChanged(modifiers)) => {
            model.active_modifiers = modifiers;
            tracing::trace!(
                "CTRL={}, CMD={}, SHIFT={}",
                modifiers.control(),
                modifiers.command(),
                modifiers.shift()
            );
            Task::none()
        }

        Keyboard(KeyPressed {
            key,
            modifiers,
            physical_key,
            ..
        }) => {
            // Escape cancels a drag
            if key == Named(Escape) && matches!(model.drag_state, Some(DragState::Active { .. })) {
                cancel_drag(model);
                return Task::none();
            }

            // Cmd/Ctrl+Q quits from anywhere, including over sheets and text fields.
            // Only a running First Aid check blocks it.
            if is_quit_shortcut(&key, physical_key, modifiers)
                && !model
                    .first_aid_sheet
                    .as_ref()
                    .is_some_and(|sheet| sheet.is_running())
            {
                return Task::done(Message::ExitProgram);
            }

            // Modal: Escape and Cmd/Ctrl+. cancel; Return confirms only if not destructive
            if let Some(dialog) = &model.confirm_dialog {
                return if cancels_alert(&key, modifiers) {
                    Task::done(Message::ConfirmDialogCancelled)
                } else if key == Named(Enter) && dialog.confirms_on_return() {
                    Task::done(Message::ConfirmDialogAccepted)
                } else {
                    Task::none()
                };
            }

            // Modal: ignores keys while fsck runs; afterwards Escape, Cmd/Ctrl+. and Return dismiss it
            if let Some(sheet) = &model.first_aid_sheet {
                if !sheet.is_running() && (cancels_alert(&key, modifiers) || key == Named(Enter)) {
                    return Task::done(Message::Disk(DiskMessage::FirstAidDismiss));
                }
                return Task::none();
            }

            // Modal: Escape and Cmd/Ctrl+. cancel; Return in its name field asks once more
            if model.erase_sheet.is_some() {
                return if cancels_alert(&key, modifiers) {
                    Task::done(Message::Disk(DiskMessage::EraseCancel))
                } else {
                    Task::none()
                };
            }

            // Modal: Escape and Cmd/Ctrl+. dismiss it
            if model.about_open {
                return if cancels_alert(&key, modifiers) {
                    Task::done(Message::CloseAbout)
                } else {
                    Task::none()
                };
            }

            if model.rename_state.is_some() {
                match key {
                    Named(Escape) => {
                        return Task::done(Message::CancelRename);
                    }
                    Named(Enter) => {
                        return Task::done(Message::CommitRename);
                    }
                    _ => {
                        return Task::none();
                    }
                }
            }

            // Modal, but its fields receive typing
            if model.login_dialog_state.is_some() {
                return login_key(&key, modifiers, model);
            }

            // Return runs the search immediately instead of renaming
            if model.search.focused && key == Named(Enter) && modifiers.is_empty() {
                return search_now(model);
            }

            let is_ctrl = modifiers.control();
            let is_cmd = modifiers.command();
            let is_shift = modifiers.shift();

            // Linux file-manager Alt navigation, before row-selection arrows
            if modifiers.alt() && !is_cmd && !is_shift {
                match key {
                    Named(ArrowLeft) => return Task::done(Message::GoBack),
                    Named(ArrowRight) => return Task::done(Message::GoForward),
                    Named(ArrowUp) => return Task::done(Message::GoUp),
                    _ => {}
                }
            }
            // Cmd/Ctrl+Alt+N: New File, since Cmd/Ctrl+N is New Window
            if is_cmd && modifiers.alt() {
                if let Character(ref c) = key {
                    if c.as_str() == "n" || c.as_str() == "N" {
                        return Task::done(Message::NewFile);
                    }

                    if c.as_str() == "s" || c.as_str() == "S" {
                        return Task::done(Message::ToggleSidebar);
                    }
                }
            }

            if is_cmd && !is_shift {
                match key {
                    Character(ref c) if c.as_str() == "a" => {
                        select_all(model);
                        return follow_search_preview(model);
                    }

                    Character(ref c) if c.as_str() == "d" => {
                        if model.anchor_entry.clone().is_some() {
                            return Task::done(Message::Duplicate);
                        }
                        return Task::none();
                    }

                    Character(ref c) if c.as_str() == "c" => {
                        return Task::done(Message::CopyItem);
                    }

                    Character(ref c) if c.as_str() == "v" => {
                        return Task::done(Message::PasteItem);
                    }

                    Character(ref c) if c.as_str() == "o" => {
                        return open_selected(model);
                    }

                    Character(ref c) if c.as_str() == "f" => {
                        return Task::done(Message::Search(SearchMessage::Focus));
                    }

                    Character(ref c) if c.as_str() == "i" => {
                        return match selection_info(model) {
                            Some(overlay) => {
                                Task::done(Message::Info(InfoMessage::Open { overlay }))
                            }
                            None => Task::none(),
                        };
                    }

                    Character(ref c) if c.as_str() == "[" => {
                        return Task::done(Message::GoBack);
                    }
                    Character(ref c) if c.as_str() == "]" => {
                        return Task::done(Message::GoForward);
                    }

                    Named(ArrowUp) => {
                        return Task::done(Message::GoUp);
                    }
                    // Cmd/Ctrl+N: New Window; New Folder is Shift+N
                    Character(ref c) if c.as_str() == "n" => {
                        return Task::done(Message::NewWindow);
                    }

                    Character(ref c) if c.as_str() == "=" || c.as_str() == "+" => {
                        return Task::done(Message::StepIconSize { bigger: true });
                    }
                    Character(ref c) if c.as_str() == "-" => {
                        return Task::done(Message::StepIconSize { bigger: false });
                    }

                    Character(ref c) if c.as_str() == "w" => {
                        return Task::done(Message::ExitProgram);
                    }
                    _ => {}
                }
            }

            if is_cmd && is_shift {
                match key {
                    Character(ref c) if c.as_str() == "N" || c.as_str() == "n" => {
                        return Task::done(Message::NewFolder);
                    }

                    Character(ref c) if c.as_str() == "+" => {
                        return Task::done(Message::StepIconSize { bigger: true });
                    }

                    Character(ref c) if c.as_str() == "." => {
                        crate::message_handlers::settings::toggle_hidden_files(model);
                        return Task::none();
                    }
                    // Cmd/Ctrl+Shift+A: About Fyndyr (no menu bar yet)
                    Character(ref c) if c.as_str() == "A" || c.as_str() == "a" => {
                        return Task::done(Message::OpenAbout);
                    }
                    _ => {}
                }
            }

            // Host view volumes: arrows select, Enter and Cmd/Ctrl+Down open
            if host_view_has_drives(model) && !is_shift {
                match key {
                    Named(Enter) if !is_cmd => return open_selected_drive(model),
                    Named(ArrowDown) if is_cmd => return open_selected_drive(model),
                    Named(ArrowLeft | ArrowUp) if !is_cmd => {
                        return step_drive(DriveStep::Previous, model)
                    }
                    Named(ArrowRight | ArrowDown) if !is_cmd => {
                        return step_drive(DriveStep::Next, model)
                    }
                    _ => {}
                }
            }

            // Cmd/Ctrl+Down opens the selection
            if is_cmd && !is_shift && key == Named(ArrowDown) {
                return open_selected(model);
            }

            // List view Left/Right collapse/expand; Shift does every selected folder
            if !is_cmd && model.path_type == PathType::List {
                match key {
                    Named(ArrowRight) if is_shift => return expand_selected_folders(model),
                    Named(ArrowLeft) if is_shift => return collapse_selected_folders(model),
                    Named(ArrowRight) => return expand_current_folder(model),
                    Named(ArrowLeft) => return collapse_current_folder(model),
                    _ => {}
                }
            }

            // Page Up/Down and Home/End scroll without changing the selection (Finder); text fields keep them
            if let Some(scroll) = PageScroll::for_key(&key, modifiers) {
                if browsing_files(model) && !text_field_has_keyboard(model) {
                    return page_scroll(scroll, model);
                }
                return Task::none();
            }

            // Icon and column views: arrows move the selection as in Finder; Shift extends it
            if model.path_type == PathType::Icon || model.path_type == PathType::Column {
                let direction = match key {
                    Named(ArrowUp) => Some(NavigationDirection::Up),
                    Named(ArrowDown) => Some(NavigationDirection::Down),
                    Named(ArrowLeft) => Some(NavigationDirection::Left),
                    Named(ArrowRight) => Some(NavigationDirection::Right),
                    _ => None,
                };
                if let Some(direction) = direction {
                    let task = handle_navigation(model, direction, is_ctrl, is_shift);
                    return Task::batch([task, follow_search_preview(model)]);
                }
            }

            match key {
                Named(ArrowUp) => {
                    let task = handle_navigation(model, NavigationDirection::Up, is_ctrl, is_shift);
                    Task::batch([task, follow_search_preview(model)])
                }
                Named(ArrowDown) => {
                    let task =
                        handle_navigation(model, NavigationDirection::Down, is_ctrl, is_shift);
                    Task::batch([task, follow_search_preview(model)])
                }

                Named(Enter) | Named(F2) if modifiers.is_empty() => rename_selected(model),
                // Move to Trash: Cmd+Backspace (Finder), and on Linux bare Delete too.
                // Bare Backspace does nothing, so pressing it to go back can't discard files.
                Named(Delete | Backspace) if is_cmd => Task::done(Message::Trash),
                Named(Delete) if trashes_on_plain_delete(modifiers, model) => {
                    Task::done(Message::Trash)
                }
                Named(Delete | Backspace) => Task::none(),
                Named(Escape) => {
                    if model.context_menu_state.is_some() {
                        Task::done(Message::CloseContextMenu)
                    } else if model.info_overlay.is_some() {
                        Task::done(Message::Info(InfoMessage::Close))
                    } else if !model.search.text.is_empty() || model.search.is_active() {
                        Task::done(Message::Search(SearchMessage::Close))
                    } else if !model.selected_entries.is_empty() {
                        deselect_all(model);
                        follow_search_preview(model)
                    } else {
                        Task::none()
                    }
                }
                _ => Task::none(),
            }
        }
        _ => Task::none(),
    }
}

/// Returns whether this is Cmd/Ctrl+Q. Falls back to the physical key, so it works on non-Latin layouts.
pub fn is_quit_shortcut(key: &Key, physical_key: Physical, modifiers: Modifiers) -> bool {
    modifiers.command()
        && !modifiers.shift()
        && !modifiers.alt()
        && matches!(key.to_latin(physical_key), Some('q' | 'Q'))
}

/// Returns whether this is Escape or Cmd/Ctrl+., which dismiss an alert or sheet.
pub fn cancels_alert(key: &Key, modifiers: Modifiers) -> bool {
    key == &Named(Escape)
        || (modifiers.command() && matches!(key, Character(text) if text.as_str() == "."))
}

/// Handles login sheet keys: Return connects, cancel keys close it.
fn login_key(key: &Key, modifiers: Modifiers, model: &Fyndyr) -> Task<Message> {
    if cancels_alert(key, modifiers) {
        return Task::done(Message::CloseLoginDialog);
    }
    let Some(dialog) = &model.login_dialog_state else {
        return Task::none();
    };
    let connecting = matches!(
        model.host_connections.get(&dialog.host.ip),
        Some(crate::hosts::connection::HostConnection::Connecting { .. })
    );
    if key == &Named(Enter) && dialog.can_connect() && !connecting {
        return Task::done(Message::ConnectHost);
    }
    Task::none()
}

/// Returns whether a bare Delete moves the selection to the Trash (Linux only, in file views, with no text field focused).
pub fn trashes_on_plain_delete(modifiers: Modifiers, model: &Fyndyr) -> bool {
    cfg!(target_os = "linux")
        && modifiers.is_empty()
        && browsing_files(model)
        && !text_field_has_keyboard(model)
}

/// Returns whether the search or a rename field has the keyboard.
fn text_field_has_keyboard(model: &Fyndyr) -> bool {
    model.search.focused || model.rename_state.is_some()
}

fn browsing_files(model: &Fyndyr) -> bool {
    matches!(
        model.selected_sidebar,
        SidebarSelection::Favorite(_) | SidebarSelection::Trash
    )
}

/// Opens the selected item, as a double-click would.
fn open_selected(model: &Fyndyr) -> Task<Message> {
    match primary_selected(model) {
        Some(entry) if browsing_files(model) => Task::done(Message::OpenEntry {
            entry: entry.clone(),
        }),
        _ => Task::none(),
    }
}

/// Starts renaming when exactly one item is selected and neither search nor Trash has the keyboard.
fn rename_selected(model: &Fyndyr) -> Task<Message> {
    if !browsing_files(model) || model.search.focused || model.is_trash_location() {
        return Task::none();
    }
    match sole_selected(model) {
        Some(entry) => Task::done(Message::StartRename {
            target: RenameTarget::Path(entry.path.clone()),
        }),
        None => Task::none(),
    }
}
