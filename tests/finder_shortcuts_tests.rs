mod common;
use futures::StreamExt;
use fyndyr::app::message::{InfoMessage, Message, SearchMessage};
use fyndyr::app::model::Fyndyr;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::file_systems::metadata::PathMetadata;
use fyndyr::hosts::connection::HostConnection;
use fyndyr::hosts::drive::Drive;
use fyndyr::hosts::host::Host;
use fyndyr::message_handlers::entry::{new_file, new_folder};
use fyndyr::message_handlers::listing::{column_listed, folder_listed};
use fyndyr::services::rename_target::RenameTarget;
use fyndyr::ui::events::handle_event;
use fyndyr::ui::info::overlay::InfoOverlay;
use fyndyr::ui::path::column::directory_column::DirectoryColumn;
use fyndyr::ui::path::path_type::PathType;
use fyndyr::ui::sidebar::selection::SidebarSelection;
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::Event;
use std::fs;
use std::path::{Path, PathBuf};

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

fn item(path: &str, is_dir: bool) -> FileSystemEntry {
    FileSystemEntry::new(
        PathBuf::from(path),
        Some(PathMetadata {
            is_dir,
            permissions: 0o644,
            ..PathMetadata::default()
        }),
    )
}

fn browsing(entries: Vec<FileSystemEntry>) -> Fyndyr {
    let anchor = entries.first().cloned();
    let mut selected_entries = std::collections::HashSet::new();
    if let Some(first) = anchor.clone() {
        selected_entries.insert(first);
    }
    Fyndyr {
        path_type: PathType::List,
        active_entry: item("/home/kenny", true),
        anchor_entry: anchor,
        selected_entries,
        file_system_entries: entries,
        ..Fyndyr::default()
    }
}

fn command_delete(key: Named) -> Vec<Message> {
    let mut model = browsing(vec![item("/home/kenny/notes.txt", false)]);
    messages(&mut model, press(Key::Named(key), Modifiers::COMMAND))
}

#[test]
fn bare_backspace_does_not_trash() {
    let mut model = browsing(vec![item("/home/kenny/notes.txt", false)]);
    let produced = messages(
        &mut model,
        press(Key::Named(Named::Backspace), Modifiers::empty()),
    );
    assert!(
        produced.is_empty(),
        "Backspace must not move anything to the Trash"
    );
}

/// Plain Delete trashes on Linux, as in Files, Dolphin and Thunar; macOS keeps Cmd+Backspace only.
#[test]
fn bare_delete_trashes_on_linux_only() {
    let mut model = browsing(vec![item("/home/kenny/notes.txt", false)]);
    let produced = messages(
        &mut model,
        press(Key::Named(Named::Delete), Modifiers::empty()),
    );
    if cfg!(target_os = "linux") {
        assert!(matches!(produced.as_slice(), [Message::Trash]));
    } else {
        assert!(produced.is_empty());
    }
}

#[test]
fn command_delete_and_backspace_trash() {
    for key in [Named::Delete, Named::Backspace] {
        assert!(
            matches!(command_delete(key).as_slice(), [Message::Trash]),
            "{key:?} with the command key moves the selection to the Trash"
        );
    }
}

#[test]
fn return_and_f2_rename_a_single_selection() {
    for key in [Named::Enter, Named::F2] {
        let mut model = browsing(vec![item("/home/kenny/notes.txt", false)]);
        let produced = messages(&mut model, press(Key::Named(key), Modifiers::empty()));
        match produced.as_slice() {
            [Message::StartRename {
                target: RenameTarget::Path(path),
            }] => assert_eq!(path, Path::new("/home/kenny/notes.txt")),
            other => panic!("{key:?} should start rename, got {other:?}"),
        }
    }
}

#[test]
fn return_does_not_rename_a_multiple_selection_or_while_searching() {
    let notes = item("/home/kenny/notes.txt", false);
    let other = item("/home/kenny/other.txt", false);
    let mut model = browsing(vec![notes.clone(), other.clone()]);
    model.selected_entries.insert(other);
    assert!(messages(
        &mut model,
        press(Key::Named(Named::Enter), Modifiers::empty())
    )
    .is_empty());

    let mut model = browsing(vec![notes]);
    model.search.focused = true;
    assert!(messages(
        &mut model,
        press(Key::Named(Named::Enter), Modifiers::empty())
    )
    .is_empty());
}

#[test]
fn command_o_and_command_down_open_without_moving_plain_arrows() {
    let notes = item("/home/kenny/notes.txt", false);
    let plans = item("/home/kenny/Plans", true);
    let mut model = browsing(vec![notes.clone(), plans.clone()]);

    let down = messages(
        &mut model,
        press(Key::Named(Named::ArrowDown), Modifiers::empty()),
    );
    assert!(down.is_empty(), "plain Down only moves the selection");
    assert_eq!(
        model
            .anchor_entry
            .as_ref()
            .map(|entry| entry.path.as_path()),
        Some(plans.path.as_path())
    );

    model.anchor_entry = Some(notes.clone());
    model.selected_entries.clear();
    model.selected_entries.insert(notes.clone());
    let open = messages(&mut model, press(character("o"), Modifiers::COMMAND));
    match open.as_slice() {
        [Message::OpenEntry { entry }] => assert_eq!(entry.path, notes.path),
        other => panic!("Cmd/Ctrl+O should open, got {other:?}"),
    }
    assert_eq!(
        model.anchor_entry.as_ref().map(|entry| &entry.path),
        Some(&notes.path)
    );

    let into = messages(
        &mut model,
        press(Key::Named(Named::ArrowDown), Modifiers::COMMAND),
    );
    match into.as_slice() {
        [Message::OpenEntry { entry }] => assert_eq!(entry.path, notes.path),
        other => panic!("Cmd/Ctrl+Down should open, got {other:?}"),
    }
}

#[test]
fn command_up_and_alt_up_open_the_parent() {
    let mut model = browsing(vec![item("/home/kenny/notes.txt", false)]);
    assert!(matches!(
        messages(
            &mut model,
            press(Key::Named(Named::ArrowUp), Modifiers::COMMAND)
        )
        .as_slice(),
        [Message::GoUp]
    ));
    assert!(matches!(
        messages(
            &mut model,
            press(Key::Named(Named::ArrowUp), Modifiers::ALT)
        )
        .as_slice(),
        [Message::GoUp]
    ));
}

#[test]
fn command_brackets_and_alt_arrows_move_through_history() {
    let mut model = browsing(vec![item("/home/kenny/notes.txt", false)]);
    assert!(matches!(
        messages(&mut model, press(character("["), Modifiers::COMMAND)).as_slice(),
        [Message::GoBack]
    ));
    assert!(matches!(
        messages(&mut model, press(character("]"), Modifiers::COMMAND)).as_slice(),
        [Message::GoForward]
    ));
    assert!(matches!(
        messages(
            &mut model,
            press(Key::Named(Named::ArrowLeft), Modifiers::ALT)
        )
        .as_slice(),
        [Message::GoBack]
    ));
    assert!(matches!(
        messages(
            &mut model,
            press(Key::Named(Named::ArrowRight), Modifiers::ALT)
        )
        .as_slice(),
        [Message::GoForward]
    ));
}

#[test]
fn command_shift_n_creates_a_folder_and_command_n_a_window() {
    let mut model = browsing(vec![]);
    assert!(matches!(
        messages(
            &mut model,
            press(character("n"), Modifiers::COMMAND | Modifiers::SHIFT)
        )
        .as_slice(),
        [Message::NewFolder]
    ));
    assert!(matches!(
        messages(
            &mut model,
            press(character("N"), Modifiers::COMMAND | Modifiers::SHIFT)
        )
        .as_slice(),
        [Message::NewFolder]
    ));
    assert!(matches!(
        messages(&mut model, press(character("n"), Modifiers::COMMAND)).as_slice(),
        [Message::NewWindow]
    ));
    assert!(matches!(
        messages(
            &mut model,
            press(character("n"), Modifiers::COMMAND | Modifiers::ALT)
        )
        .as_slice(),
        [Message::NewFile]
    ));
}

#[test]
fn command_f_focuses_search_and_command_i_opens_get_info() {
    let mut model = browsing(vec![item("/home/kenny/notes.txt", false)]);
    assert!(matches!(
        messages(&mut model, press(character("f"), Modifiers::COMMAND)).as_slice(),
        [Message::Search(SearchMessage::Focus)]
    ));
    let info = messages(&mut model, press(character("i"), Modifiers::COMMAND));
    match info.as_slice() {
        [Message::Info(InfoMessage::Open {
            overlay: InfoOverlay::Path(path_info),
        })] => assert_eq!(path_info.entry.path, Path::new("/home/kenny/notes.txt")),
        other => panic!("Cmd/Ctrl+I should open Get Info, got {other:?}"),
    }

    model.path_type = PathType::Column;
    assert!(
        messages(&mut model, press(character("i"), Modifiers::COMMAND)).is_empty(),
        "column view's menu has no Get Info for a file"
    );
    model.file_system_entries = vec![item("/home/kenny/Plans", true)];
    model.selected_entries.clear();
    let plans = item("/home/kenny/Plans", true);
    model.selected_entries.insert(plans.clone());
    model.anchor_entry = Some(plans);
    assert!(matches!(
        messages(&mut model, press(character("i"), Modifiers::COMMAND)).as_slice(),
        [Message::Info(InfoMessage::Open {
            overlay: InfoOverlay::Path(_),
        })]
    ));
}

#[test]
fn return_on_the_host_grid_still_opens_the_volume() {
    let drive = Drive {
        name: "sda1".to_string(),
        mount_point: "/mnt/data".to_string(),
        ..Drive::default()
    };
    let host_ip = "127.0.0.1".to_string();
    let mut host_connections = std::collections::HashMap::new();
    host_connections.insert(
        host_ip.clone(),
        HostConnection::Disconnected {
            host: Host {
                ip: host_ip.clone(),
                drives: vec![drive.clone()],
                active_drive: drive,
                ..Host::default()
            },
        },
    );
    let mut selected_entries = std::collections::HashSet::new();
    selected_entries.insert(item("/home/kenny/notes.txt", false));
    let mut model = Fyndyr {
        selected_sidebar: SidebarSelection::Host,
        host_ip,
        host_connections,
        selected_entries,
        ..Fyndyr::default()
    };
    let produced = messages(
        &mut model,
        press(Key::Named(Named::Enter), Modifiers::empty()),
    );
    assert!(
        matches!(produced.as_slice(), [Message::OpenDrive { .. }]),
        "Return on the host grid opens the volume, got {produced:?}"
    );
}

#[test]
fn creating_a_folder_or_file_renames_it_after_its_listing() {
    let dir = tempfile::tempdir().unwrap();
    for (create, name, directory) in [
        (
            new_folder as fn(&mut Fyndyr) -> iced::Task<Message>,
            "Untitled folder",
            true,
        ),
        (new_file, "Untitled file", false),
    ] {
        let mut model = Fyndyr {
            active_entry: FileSystemEntry::new(dir.path().to_path_buf(), None),
            ..Fyndyr::default()
        };
        let task = create(&mut model);
        common::finish_task(&mut model, task);
        let path = dir.path().join(name);
        assert!(path.exists());
        assert!(
            model.rename_state.is_none(),
            "not until the listing arrives"
        );
        let pending = model.pending_rename.clone().expect("rename is waiting");
        assert!(!pending.column);
        // A listing from an older request must not start or drop the rename
        let _ = folder_listed(0, dir.path().to_path_buf(), Ok(vec![]), &mut model);
        assert!(model.rename_state.is_none());
        assert_eq!(
            model.pending_rename.as_ref().map(|pending| &pending.path),
            Some(&path)
        );

        let entry = FileSystemEntry::from_local(path.clone(), fs::symlink_metadata(&path).unwrap());
        assert_eq!(entry.is_dir(), directory);
        let _ = folder_listed(
            pending.generation,
            dir.path().to_path_buf(),
            Ok(vec![entry]),
            &mut model,
        );
        match &model.rename_state {
            Some(rename) => {
                assert!(rename.target.is_path(&path));
                assert_eq!(rename.text, name);
            }
            None => panic!("{name} should be in inline rename"),
        }
        model.rename_state = None;
        model.pending_rename = None;
        let _ = fs::remove_dir_all(&path).or_else(|_| fs::remove_file(&path));
    }
}

#[test]
fn a_new_folder_in_a_column_renames_when_that_column_is_listed() {
    let dir = tempfile::tempdir().unwrap();
    let child = dir.path().join("child");
    fs::create_dir(&child).unwrap();
    let mut model = Fyndyr {
        path_type: PathType::Column,
        active_entry: FileSystemEntry::new(dir.path().to_path_buf(), None),
        directory_columns: vec![
            DirectoryColumn {
                path: dir.path().to_path_buf(),
                ..DirectoryColumn::default()
            },
            DirectoryColumn {
                path: child.clone(),
                ..DirectoryColumn::default()
            },
        ],
        ..Fyndyr::default()
    };
    let task = new_folder(&mut model);
    common::finish_task(&mut model, task);
    let path = child.join("Untitled folder");
    let pending = model
        .pending_rename
        .clone()
        .expect("column rename is waiting");
    assert!(pending.column);
    let entry = FileSystemEntry::from_local(path.clone(), fs::symlink_metadata(&path).unwrap());
    let _ = column_listed(pending.generation, child, Ok(vec![entry]), &mut model);
    assert!(model
        .rename_state
        .as_ref()
        .is_some_and(|rename| rename.target.is_path(&path)));
}
