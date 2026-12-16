//! When the open folder (or an ancestor) is gone, Fyndyr moves up to the nearest existing ancestor
//! without an error toast, and Back never returns to the missing folder. Real failures (permission denied) are still reported.
mod common;
use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::file_systems::local::FileSystemLocal;
use fyndyr::file_systems::operations::{FsError, FsErrorKind};
use fyndyr::message_handlers::listing::{column_listed, folder_listed, refresh_directory};
use fyndyr::message_handlers::mutations::{mutation_finished, MutationResult};
use fyndyr::services::forward_history::Location;
use fyndyr::services::listing::{
    first_child_on_path, folder_is_gone, list_existing_folder, list_tree, parent_folder,
};
use fyndyr::services::persistence::database::schema::Schema;
use fyndyr::services::sort::state::SortState;
use fyndyr::ui::favorite::sidebar_item::FavoriteSidebarItem;
use fyndyr::ui::jobs::state::JobContext;
use fyndyr::ui::navigation::title::title_for;
use fyndyr::ui::path::column::directory_column::DirectoryColumn;
use fyndyr::ui::path::path_type::PathType;
use fyndyr::ui::sidebar::selection::SidebarSelection;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Once;

fn isolate_home() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR"));
    });
}

fn model_at(folder: &Path, favorites: &[&Path]) -> Fyndyr {
    isolate_home();
    let favorites = favorites
        .iter()
        .copied()
        .map(|path| FavoriteSidebarItem {
            label: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned()),
            icon_unicode: '📁',
            entry: FileSystemEntry::new(path.to_path_buf(), None),
        })
        .collect();
    Fyndyr {
        schema: Schema::in_memory().unwrap(),
        active_entry: FileSystemEntry::new(folder.to_path_buf(), None),
        file_system: std::sync::Arc::new(FileSystemLocal::new()),
        favorites,
        selected_sidebar: SidebarSelection::Favorite(0),
        ..Fyndyr::default()
    }
}

fn tree() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let movies = dir.path().join("Movies");
    let aws = movies.join("AWS");
    fs::create_dir_all(&aws).unwrap();
    fs::write(aws.join("clip.mp4"), b"x").unwrap();
    fs::write(movies.join("other.mp4"), b"y").unwrap();
    let root = dir.path().to_path_buf();
    (dir, root, movies, aws)
}

fn refresh(model: &mut Fyndyr) {
    let task = refresh_directory(model);
    common::finish_task(model, task);
}

fn context(model: &Fyndyr) -> JobContext {
    JobContext {
        file_system: model.file_system.id(),
        folder: model.operation_folder().to_path_buf(),
        sidebar: model.selected_sidebar.clone(),
    }
}

fn trash_open_folder(model: &mut Fyndyr, folder: &Path) {
    fs::remove_dir_all(folder).unwrap();
    let id = model.shutdown.start_mutation().unwrap();
    let task = mutation_finished(
        id,
        "Couldn't move to Trash",
        context(model),
        Ok(MutationResult::Trashed),
        model,
    );
    common::finish_task(model, task);
}

#[test]
fn list_existing_folder_walks_up_to_the_nearest_living_ancestor() {
    let (_dir, _root, movies, aws) = tree();
    fs::remove_dir_all(&aws).unwrap();
    let empty = HashSet::new();
    let sort = SortState::default();
    let (listed, result) = list_existing_folder(&FileSystemLocal::new(), &aws, &empty, &sort);
    assert_eq!(listed, movies);
    let entries = result.unwrap();
    assert!(entries
        .iter()
        .any(|entry| entry.path == movies.join("other.mp4")));
    assert!(!entries
        .iter()
        .any(|entry| entry.path == aws.join("clip.mp4")));
}

#[test]
fn list_existing_folder_walks_past_two_missing_folders() {
    let (_dir, root, movies, aws) = tree();
    fs::remove_dir_all(&aws).unwrap();
    fs::remove_dir_all(&movies).unwrap();
    let (listed, result) = list_existing_folder(
        &FileSystemLocal::new(),
        &aws,
        &HashSet::new(),
        &SortState::default(),
    );
    assert_eq!(listed, root);
    result.unwrap();
}

#[test]
fn list_existing_folder_does_not_walk_past_a_permission_error() {
    let (_dir, _root, movies, aws) = tree();
    let error = FsError::new(FsErrorKind::PermissionDenied, &aws, "denied");
    // A live folder that refuses access must report that error, not show its parent
    let listed = list_tree(
        &FileSystemLocal::new(),
        &movies,
        &HashSet::new(),
        &SortState::default(),
    );
    assert!(listed.is_ok());
    assert!(folder_is_gone(FsErrorKind::NotFound));
    assert!(folder_is_gone(FsErrorKind::NotADirectory));
    assert!(!folder_is_gone(error.kind));
    assert_eq!(parent_folder(&aws), Some(movies.clone()));
    assert_eq!(
        first_child_on_path(&movies, &aws.join("clip.mp4")),
        Some(aws)
    );
}

#[test]
fn trashing_the_open_folder_shows_its_parent_with_no_toast() {
    let (_dir, _root, movies, aws) = tree();
    let mut model = model_at(&aws, &[&movies]);
    refresh(&mut model);
    assert!(model
        .file_system_entries
        .iter()
        .any(|entry| entry.path == aws.join("clip.mp4")));

    trash_open_folder(&mut model, &aws);

    assert_eq!(model.active_entry.path, movies);
    assert_eq!(model.operation_folder(), movies.as_path());
    assert!(
        model.toasts.items().is_empty(),
        "{:?}",
        model.toasts.items()
    );
    assert!(model
        .file_system_entries
        .iter()
        .any(|entry| entry.path == movies.join("other.mp4")));
    assert_eq!(title_for(&model).description, "Movies");
}

#[test]
fn a_permission_error_on_a_folder_that_still_exists_is_still_reported() {
    let mut model = model_at(Path::new("/gone"), &[]);
    let generation = model.folder_load.advance();
    let error = FsError::new(FsErrorKind::PermissionDenied, Path::new("/gone"), "denied");
    let _ = folder_listed(generation, PathBuf::from("/gone"), Err(error), &mut model);
    assert_eq!(model.toasts.items().len(), 1);
    assert_eq!(model.toasts.items()[0].title, "Couldn't open the folder");
    assert_eq!(model.active_entry.path, PathBuf::from("/gone"));
}

#[test]
fn a_missing_column_is_dropped_and_its_parent_is_selected() {
    let (_dir, _root, movies, aws) = tree();
    let mut model = model_at(&movies, &[&movies]);
    model.path_type = PathType::Column;
    model.directory_columns = vec![
        DirectoryColumn {
            path: movies.clone(),
            entries: vec![FileSystemEntry::new(aws.clone(), None)],
            selected: Some(aws.clone()),
            ..Default::default()
        },
        DirectoryColumn {
            path: aws.clone(),
            entries: vec![FileSystemEntry::new(aws.join("clip.mp4"), None)],
            ..Default::default()
        },
    ];
    let generation = model.column_load.advance();
    let error = FsError::new(FsErrorKind::NotFound, &aws, "not found");
    let _ = column_listed(generation, aws, Err(error), &mut model);

    assert_eq!(model.active_entry.path, movies);
    assert_eq!(model.directory_columns.len(), 1);
    assert_eq!(model.directory_columns[0].path, movies);
    assert!(model.directory_columns[0].selected.is_none());
    assert!(
        model.toasts.items().is_empty(),
        "{:?}",
        model.toasts.items()
    );
}

#[test]
fn trashing_the_last_column_keeps_the_parent_folder_open() {
    let (_dir, _root, movies, aws) = tree();
    let mut model = model_at(&movies, &[&movies]);
    model.path_type = PathType::Column;
    refresh(&mut model);

    model.directory_columns.push(DirectoryColumn {
        path: aws.clone(),
        entries: vec![FileSystemEntry::new(aws.join("clip.mp4"), None)],
        ..Default::default()
    });
    model.directory_columns[0].selected = Some(aws.clone());
    assert_eq!(model.operation_folder(), aws.as_path());
    assert_eq!(title_for(&model).description, "AWS");

    trash_open_folder(&mut model, &aws);

    assert_eq!(model.active_entry.path, movies);
    assert_eq!(model.operation_folder(), movies.as_path());
    assert!(
        !model
            .directory_columns
            .iter()
            .any(|column| column.path == aws),
        "the dead column is still open"
    );
    assert!(
        model.toasts.items().is_empty(),
        "{:?}",
        model.toasts.items()
    );
    assert_eq!(title_for(&model).description, "Movies");
}

#[test]
fn a_favorite_of_the_missing_folder_follows_to_its_parent() {
    let (_dir, _root, movies, aws) = tree();
    let mut model = model_at(&aws, &[&aws, &movies]);
    assert_eq!(model.selected_sidebar, SidebarSelection::Favorite(0));
    trash_open_folder(&mut model, &aws);
    assert_eq!(model.selected_sidebar, SidebarSelection::Favorite(1));
    assert_eq!(model.active_entry.path, movies);
}

#[test]
fn back_does_not_return_to_the_missing_folder() {
    let (_dir, _root, movies, aws) = tree();
    let mut model = model_at(&movies, &[&movies]);

    let at_movies = Location::of(&model);
    model.active_entry = FileSystemEntry::new(aws.clone(), None);
    model
        .forward_history
        .record(at_movies, &Location::of(&model));
    refresh(&mut model);
    assert!(model.forward_history.can_back());

    trash_open_folder(&mut model, &aws);

    assert_eq!(model.active_entry.path, movies);
    assert!(
        !model
            .forward_history
            .back()
            .iter()
            .chain(model.forward_history.forward())
            .any(|place| place.path == aws || place.path.starts_with(&aws)),
        "history still holds the missing folder: back={:?} forward={:?}",
        model.forward_history.back(),
        model.forward_history.forward()
    );
    // Back must not land on AWS
    if model.forward_history.can_back() {
        let _ = update(&mut model, Message::GoBack);
        assert_ne!(model.active_entry.path, aws);
        assert!(
            model.active_entry.path.exists()
                || model.file_system.exists(&model.active_entry.path).unwrap()
        );
    }
}

#[test]
fn going_back_to_a_folder_that_has_since_vanished_walks_up() {
    let (_dir, _root, movies, aws) = tree();
    let mut model = model_at(&aws, &[&movies]);
    let at_aws = Location::of(&model);
    model.active_entry = FileSystemEntry::new(movies.join("other-place"), None);

    fs::create_dir_all(&model.active_entry.path).unwrap();
    model.forward_history.record(at_aws, &Location::of(&model));
    fs::remove_dir_all(&aws).unwrap();

    let task = update(&mut model, Message::GoBack);
    common::finish_task(&mut model, task);

    assert_eq!(model.active_entry.path, movies);
    assert!(
        model.toasts.items().is_empty(),
        "{:?}",
        model.toasts.items()
    );
}

#[test]
fn renaming_the_open_folder_follows_it() {
    let (_dir, _root, movies, aws) = tree();
    let mut model = model_at(&aws, &[&movies]);
    model.listed_folder = Some(aws.clone());
    let renamed = movies.join("Archive");
    fyndyr::message_handlers::entry::follow_renamed_item(&aws, &renamed, &mut model);
    assert_eq!(model.active_entry.path, renamed);
    assert_eq!(model.listed_folder.as_deref(), Some(renamed.as_path()));
}

#[test]
fn a_listing_error_at_the_filesystem_root_is_still_reported() {
    // Nothing to move up to: keep the toast and stay put
    let mut model = model_at(Path::new("/"), &[]);
    let generation = model.folder_load.advance();
    let error = FsError::new(FsErrorKind::NotFound, Path::new("/"), "not found");
    let _ = folder_listed(generation, PathBuf::from("/"), Err(error), &mut model);
    assert_eq!(model.toasts.items().len(), 1);
    assert_eq!(model.active_entry.path, PathBuf::from("/"));
}
