mod common;
use common::FaultyFs;
use fyndyr::app::{message::Message, model::Fyndyr, update::update};
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::services::persistence::database::schema::Schema;
use fyndyr::ui::sidebar::selection::SidebarSelection;
use std::fs;
use std::sync::Arc;

fn model_at(path: &std::path::Path) -> Fyndyr {
    Fyndyr {
        schema: Schema::in_memory().unwrap(),
        selected_sidebar: SidebarSelection::Favorite(0),
        active_entry: FileSystemEntry::new(path.to_path_buf(), None),
        ..Default::default()
    }
}

#[test]
fn back_returns_to_previous_folder_instead_of_parent() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    let mut model = model_at(&a);
    let _ = update(&mut model, Message::OpenPath { path: b.clone() });
    let _ = update(&mut model, Message::GoBack);
    assert_eq!(model.active_entry.path, a);
    let _ = update(&mut model, Message::GoForward);
    assert_eq!(model.active_entry.path, b);
    let _ = update(&mut model, Message::GoUp);
    assert_eq!(model.active_entry.path, dir.path());
    let _ = update(&mut model, Message::GoBack);
    assert_eq!(model.active_entry.path, b);
}

#[test]
fn navigating_after_back_discards_the_forward_branch() {
    let dir = tempfile::tempdir().unwrap();
    let mut model = model_at(dir.path());
    let _ = update(
        &mut model,
        Message::OpenPath {
            path: dir.path().join("a"),
        },
    );
    let _ = update(&mut model, Message::GoBack);
    assert!(model.forward_history.can_forward());
    let _ = update(
        &mut model,
        Message::OpenPath {
            path: dir.path().join("b"),
        },
    );
    assert!(!model.forward_history.can_forward());
}

#[test]
fn history_restores_the_filesystem_not_just_its_path() {
    use fyndyr::services::forward_history::Location;
    let dir = tempfile::tempdir().unwrap();
    let mut model = model_at(dir.path());
    model.file_system = Arc::new(FaultyFs::remote());
    let old_id = model.file_system.id();
    let before = Location::of(&model);
    model.file_system = Arc::new(FaultyFs::remote());
    let new_id = model.file_system.id();
    let after = Location::of(&model);
    model.forward_history.record(before, &after);
    let _ = update(&mut model, Message::GoBack);
    assert_eq!(model.file_system.id(), old_id);
    let _ = update(&mut model, Message::GoForward);
    assert_eq!(model.file_system.id(), new_id);
}

#[test]
fn refresh_and_empty_history_do_not_create_navigation() {
    let dir = tempfile::tempdir().unwrap();
    let mut model = model_at(dir.path());
    let _ = update(&mut model, Message::GoBack);
    let _ = update(&mut model, Message::GoForward);
    let _ = update(
        &mut model,
        Message::OpenPath {
            path: dir.path().to_path_buf(),
        },
    );
    assert!(!model.forward_history.can_back());
    assert!(!model.forward_history.can_forward());
}
