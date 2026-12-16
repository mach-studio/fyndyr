use fyndyr::app::model::*;
use fyndyr::file_systems::entry::*;
use fyndyr::file_systems::metadata::*;
use fyndyr::message_handlers::favorite::*;
use fyndyr::services::persistence::database::schema::*;
use fyndyr::ui::drag_and_drop::entry::*;
use fyndyr::ui::favorite::sidebar_item::*;
use std::path::PathBuf;
use std::sync::Once;

/// Returns a window model with its own in-memory database.
fn model() -> Fyndyr {
    static DATA_HOME: Once = Once::new();
    DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));

    let mut model = Fyndyr {
        schema: Schema::in_memory().unwrap(),
        ..Default::default()
    };
    model.favorites.clear();
    model
}

fn favorite(label: &str, path: &str) -> FavoriteSidebarItem {
    FavoriteSidebarItem {
        label: label.to_string(),
        icon_unicode: ' ',
        entry: FileSystemEntry::new(PathBuf::from(path), None),
    }
}

/// Returns a folder dropped on the sidebar, as the file list would give it.
fn folder(path: &str) -> FileSystemEntry {
    FileSystemEntry::new(
        PathBuf::from(path),
        Some(PathMetadata {
            is_dir: true,
            ..Default::default()
        }),
    )
}

fn add(path: &str, model: &mut Fyndyr) {
    let _ = add_entries_to_sidebar(vec![folder(path)], model);
}

fn paths(model: &Fyndyr) -> Vec<PathBuf> {
    model
        .favorites
        .iter()
        .map(|f| f.entry.path.clone())
        .collect()
}

#[test]
fn test_a_favorite_named_like_another_is_still_added() {
    let mut model = model();
    add("/home/me/Pic", &mut model);
    add("/home/me/Pictures", &mut model);
    add("/elsewhere/Pic", &mut model);
    assert_eq!(
        paths(&model),
        ["/home/me/Pic", "/home/me/Pictures", "/elsewhere/Pic"].map(PathBuf::from)
    );
}

#[test]
fn test_the_same_folder_is_added_once() {
    let mut model = model();
    add("/home/me/Pictures", &mut model);
    add("/home/me/Pictures", &mut model);
    assert_eq!(paths(&model), [PathBuf::from("/home/me/Pictures")]);
}

#[test]
fn test_removing_a_favorite_keeps_others_with_the_same_label() {
    let mut model = model();
    model.favorites = vec![
        favorite("Pic", "/home/me/Pic"),
        favorite("pic", "/elsewhere/pic"),
    ];
    let _ = remove_favorite(favorite("Pic", "/home/me/Pic"), &mut model);
    assert_eq!(paths(&model), [PathBuf::from("/elsewhere/pic")]);
}
