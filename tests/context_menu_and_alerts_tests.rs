mod common;
use futures::StreamExt;
use fyndyr::app::message::{Message, ShutdownMessage};
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::file_systems::local::FileSystemLocal;
use fyndyr::file_systems::tagged_entries::TaggedEntries;
use fyndyr::hosts::connection::HostConnection;
use fyndyr::hosts::host::Host;
use fyndyr::hosts::login_dialog_state::LoginDialogState;
use fyndyr::services::shutdown::ShutdownPhase;
use fyndyr::services::sort::state::SortState;
use fyndyr::ui::confirm_dialog::state::ConfirmDialog;
use fyndyr::ui::context_menu::background::background_context_menu;
use fyndyr::ui::context_menu::column::column_context_menu;
use fyndyr::ui::context_menu::item::ContextMenuItem;
use fyndyr::ui::events::handle_event;
use fyndyr::ui::jobs::state::JobKind;
use fyndyr::ui::path::context_menu::path_context_menu;
use fyndyr::ui::shutdown::{shutdown_buttons, ShutdownButtonRole};
use fyndyr::ui::trash::context_menu::trash_context_menu;
use fyndyr::ui::trash::sidebar_item::TrashSidebarItem;
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::Event;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

fn character(text: &str) -> Key {
    Key::Character(text.into())
}

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Keyboard(iced::keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: iced::keyboard::key::Physical::Unidentified(
            iced::keyboard::key::NativeCode::Unidentified,
        ),
        location: iced::keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    })
}

fn messages(model: &mut Fyndyr, event: Event) -> Vec<Message> {
    let task = handle_event(model, event);
    let mut out = Vec::new();
    if let Some(mut stream) = iced_runtime::task::into_stream(task) {
        futures::executor::block_on(async {
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(message) = action {
                    out.push(message);
                }
            }
        });
    }
    out
}

fn file() -> FileSystemEntry {
    FileSystemEntry::new(PathBuf::from("/home/kenny/notes.txt"), None)
}

fn action(
    items: &[ContextMenuItem],
    predicate: impl Fn(&Message) -> bool,
) -> Option<&ContextMenuItem> {
    items.iter().find(|item| match item {
        ContextMenuItem::Action { action, .. } => predicate(action),
        _ => false,
    })
}

fn enabled(items: &[ContextMenuItem], predicate: impl Fn(&Message) -> bool) -> Option<bool> {
    action(items, predicate).and_then(|item| match item {
        ContextMenuItem::Action { enabled, .. } => Some(*enabled),
        _ => None,
    })
}

fn label(items: &[ContextMenuItem], predicate: impl Fn(&Message) -> bool) -> Option<&str> {
    action(items, predicate).and_then(|item| match item {
        ContextMenuItem::Action { label, .. } => Some(label.as_str()),
        _ => None,
    })
}

fn has_sort_by(items: &[ContextMenuItem]) -> bool {
    items.iter().any(|item| {
        matches!(
            item,
            ContextMenuItem::SubMenu { label, .. } if label == "Sort By"
        )
    })
}

fn has_share(items: &[ContextMenuItem]) -> bool {
    items
        .iter()
        .any(|item| matches!(item, ContextMenuItem::Action { label, .. } if label == "Share"))
}

#[test]
fn paste_follows_the_clipboard_and_share_is_not_offered() {
    let entry = file();
    let selected = HashSet::new();
    let empty = path_context_menu(&entry, &selected, false);
    assert_eq!(
        enabled(&empty, |message| matches!(message, Message::PasteItem)),
        Some(false)
    );
    let full = path_context_menu(&entry, &selected, true);
    assert_eq!(
        enabled(&full, |message| matches!(message, Message::PasteItem)),
        Some(true)
    );
    assert!(!has_share(&full));
    assert!(!has_sort_by(&full));

    let column = column_context_menu(&entry, &selected, false);
    assert_eq!(
        enabled(&column, |message| matches!(message, Message::PasteItem)),
        Some(false)
    );
    assert!(!has_share(&column));
    assert!(!has_sort_by(&column));

    let background = background_context_menu(&entry, &SortState::default(), false);
    assert_eq!(
        enabled(&background, |message| matches!(message, Message::PasteItem)),
        Some(false)
    );
    assert!(has_sort_by(&background));
    assert!(has_sort_by(&background_context_menu(
        &entry,
        &SortState::default(),
        true
    )));
}

#[test]
fn item_menu_groups_open_trash_and_info_without_sort_by() {
    let menu = path_context_menu(&file(), &HashSet::new(), false);
    let labels: Vec<&str> = menu
        .iter()
        .map(|item| match item {
            ContextMenuItem::Action { label, .. } => label.as_str(),
            ContextMenuItem::Separator => "—",
            ContextMenuItem::SubMenu { label, .. } => label.as_str(),
        })
        .collect();
    assert_eq!(
        labels,
        [
            "Open",
            "—",
            "Move to Trash",
            "—",
            "Get Info",
            "Rename",
            "Compress \u{201c}notes.txt\u{201d}",
            "Duplicate",
            "—",
            "Copy",
            "Paste",
        ]
    );
}

#[test]
fn empty_trash_menu_uses_an_ellipsis_and_return_confirms() {
    let menu = trash_context_menu(&TrashSidebarItem::default());
    assert_eq!(
        label(&menu, |message| matches!(message, Message::EmptyTrash)),
        Some("Empty Trash\u{2026}")
    );
    let dialog = ConfirmDialog::empty_trash();
    assert!(!dialog.destructive);
    assert!(dialog.confirms_on_return());
    assert_eq!(dialog.confirm_label, "Empty Trash");

    let mut model = Fyndyr {
        confirm_dialog: Some(ConfirmDialog::empty_trash()),
        ..Fyndyr::default()
    };
    assert!(matches!(
        messages(
            &mut model,
            press(Key::Named(Named::Enter), Modifiers::empty())
        )
        .as_slice(),
        [Message::ConfirmDialogAccepted]
    ));
}

#[test]
fn return_confirms_only_non_destructive_alerts_and_period_cancels() {
    let mut model = Fyndyr {
        confirm_dialog: Some(ConfirmDialog::empty_trash()),
        ..Fyndyr::default()
    };
    assert!(matches!(
        messages(&mut model, press(character("."), Modifiers::COMMAND)).as_slice(),
        [Message::ConfirmDialogCancelled]
    ));
    assert!(matches!(
        messages(
            &mut model,
            press(Key::Named(Named::Escape), Modifiers::empty())
        )
        .as_slice(),
        [Message::ConfirmDialogCancelled]
    ));

    let items = TaggedEntries::new(Arc::new(FileSystemLocal::new()), vec![file()]);
    model.confirm_dialog = Some(ConfirmDialog::delete_permanently(items));
    assert!(
        ConfirmDialog::delete_permanently(TaggedEntries::new(
            Arc::new(FileSystemLocal::new()),
            vec![file()],
        ))
        .destructive
    );
    assert!(
        messages(
            &mut model,
            press(Key::Named(Named::Enter), Modifiers::empty())
        )
        .is_empty(),
        "a destructive warning is not the Return default"
    );
    assert!(matches!(
        messages(&mut model, press(character("."), Modifiers::COMMAND)).as_slice(),
        [Message::ConfirmDialogCancelled]
    ));
}

#[test]
fn return_connects_a_login_sheet_and_escape_closes_it() {
    let mut model = Fyndyr {
        login_dialog_state: Some(LoginDialogState {
            username: "kenny".to_string(),
            host: Host {
                ip: "10.0.0.2".to_string(),
                ..Host::default()
            },
            ..LoginDialogState::default()
        }),
        ..Fyndyr::default()
    };
    assert!(matches!(
        messages(
            &mut model,
            press(Key::Named(Named::Enter), Modifiers::empty())
        )
        .as_slice(),
        [Message::ConnectHost]
    ));
    model.login_dialog_state.as_mut().unwrap().username.clear();
    assert!(messages(
        &mut model,
        press(Key::Named(Named::Enter), Modifiers::empty())
    )
    .is_empty());
    model.host_connections.insert(
        "10.0.0.2".to_string(),
        HostConnection::Connecting {
            host: Host {
                ip: "10.0.0.2".to_string(),
                ..Host::default()
            },
        },
    );
    model.login_dialog_state.as_mut().unwrap().username = "kenny".to_string();
    assert!(
        messages(
            &mut model,
            press(Key::Named(Named::Enter), Modifiers::empty())
        )
        .is_empty(),
        "a connection already under way is not started again"
    );
    assert!(matches!(
        messages(
            &mut model,
            press(Key::Named(Named::Escape), Modifiers::empty())
        )
        .as_slice(),
        [Message::CloseLoginDialog]
    ));
}

#[test]
fn shutdown_sheet_stacks_default_then_destructive_then_cancel() {
    let buttons = shutdown_buttons(ShutdownPhase::Confirming, true);
    assert_eq!(
        buttons
            .iter()
            .map(|button| (button.label, button.message, button.role))
            .collect::<Vec<_>>(),
        vec![
            (
                "Wait and Quit",
                ShutdownMessage::Wait,
                ShutdownButtonRole::Primary
            ),
            (
                "Cancel Jobs and Quit",
                ShutdownMessage::CancelJobs,
                ShutdownButtonRole::Destructive
            ),
            (
                "Keep Open",
                ShutdownMessage::KeepOpen,
                ShutdownButtonRole::Secondary
            ),
        ]
    );
    assert_eq!(
        shutdown_buttons(ShutdownPhase::Waiting, true)
            .iter()
            .map(|button| button.label)
            .collect::<Vec<_>>(),
        vec!["Cancel Jobs and Quit", "Keep Open"]
    );

    let mut model = Fyndyr::default();
    model.shutdown.phase = ShutdownPhase::Confirming;
    let _ = model.jobs.start(JobKind::Paste, "Copying".to_string());
    let _ = update(
        &mut model,
        Message::Event {
            event: press(Key::Named(Named::Enter), Modifiers::empty()),
        },
    );
    assert_eq!(model.shutdown.phase, ShutdownPhase::Waiting);
    assert!(!model.jobs.is_empty(), "Wait does not cancel the job");

    model.shutdown.phase = ShutdownPhase::Confirming;
    let _ = update(
        &mut model,
        Message::Event {
            event: press(character("."), Modifiers::COMMAND),
        },
    );
    assert_eq!(model.shutdown.phase, ShutdownPhase::Running);

    model.shutdown.phase = ShutdownPhase::Confirming;
    let _ = update(
        &mut model,
        Message::Event {
            event: press(Key::Named(Named::Escape), Modifiers::empty()),
        },
    );
    assert_eq!(model.shutdown.phase, ShutdownPhase::Running);
}
