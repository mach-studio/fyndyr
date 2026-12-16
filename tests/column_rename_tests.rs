mod common;
use fyndyr::app::message::*;
use fyndyr::app::model::*;
use fyndyr::app::update::*;
use fyndyr::file_systems::entry::*;
use fyndyr::message_handlers::entry::*;
use fyndyr::services::rename_target::*;
use fyndyr::ui::path::column::directory_column::*;
use fyndyr::ui::path::path_type::*;
use fyndyr::ui::sidebar::selection::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Once;

fn entry(path: &Path) -> FileSystemEntry {
    FileSystemEntry::new(path.to_path_buf(), None)
}

/// Returns columns open on `root`, then `root/docs`, with `root/docs/notes.txt` selected and previewed.
fn columns_model(root: &Path) -> Fyndyr {
    static DATA_HOME: Once = Once::new();
    DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
    let docs = root.join("docs");
    let notes = docs.join("notes.txt");
    fs::create_dir_all(&docs).unwrap();
    fs::write(&notes, "n").unwrap();
    fs::write(root.join("taken.txt"), "t").unwrap();
    Fyndyr {
        selected_sidebar: SidebarSelection::Favorite(0),
        active_entry: entry(root),
        path_type: PathType::Column,
        directory_columns: vec![
            DirectoryColumn {
                path: root.to_path_buf(),
                entries: vec![entry(&docs), entry(&root.join("taken.txt"))],
                selected: Some(docs.clone()),
                ..Default::default()
            },
            DirectoryColumn {
                path: docs.clone(),
                entries: vec![entry(&notes)],
                selected: Some(notes.clone()),
                ..Default::default()
            },
        ],
        preview_column: Some(entry(&notes)),
        ..Default::default()
    }
}

fn rename(model: &mut Fyndyr, path: PathBuf, typed: &str) {
    let _ = start_rename(RenameTarget::Path(path), model);
    let _ = rename_changed(typed.into(), model);
}

#[test]
fn test_renamed_path() {
    let old = Path::new("/a/docs");
    let new = Path::new("/a/papers");
    assert_eq!(renamed_path(old, old, new), Some(new.to_path_buf()));
    assert_eq!(
        renamed_path(Path::new("/a/docs/x/y.txt"), old, new),
        Some(PathBuf::from("/a/papers/x/y.txt"))
    );
    // Only whole names: a sibling that merely starts the same is untouched
    assert_eq!(renamed_path(Path::new("/a/docs2"), old, new), None);
    assert_eq!(renamed_path(Path::new("/a"), old, new), None);
}

#[test]
fn test_renaming_a_file_in_a_column_keeps_it_selected_and_previewed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut model = columns_model(root);
    let notes = root.join("docs/notes.txt");
    let renamed = root.join("docs/minutes.txt");
    rename(&mut model, notes.clone(), "minutes.txt");

    let task = update(&mut model, Message::CommitRename);
    common::finish_task(&mut model, task);

    assert!(model.rename_state.is_none());
    assert!(renamed.exists() && !notes.exists());
    assert_eq!(model.directory_columns.len(), 2, "no column is closed");
    assert_eq!(model.directory_columns[1].selected, Some(renamed.clone()));
    assert_eq!(model.directory_columns[1].entries[0].path, renamed);
    assert_eq!(model.preview_column.as_ref().unwrap().path, renamed);
}

#[test]
fn test_renaming_an_open_folder_moves_the_columns_right_of_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut model = columns_model(root);
    let papers = root.join("papers");
    rename(&mut model, root.join("docs"), "papers");

    let task = update(&mut model, Message::CommitRename);
    common::finish_task(&mut model, task);

    assert!(papers.join("notes.txt").exists());
    assert_eq!(model.directory_columns.len(), 2);
    assert_eq!(model.directory_columns[0].selected, Some(papers.clone()));
    assert_eq!(model.directory_columns[0].entries[0].path, papers);
    assert_eq!(model.directory_columns[1].path, papers);
    assert_eq!(
        model.directory_columns[1].selected,
        Some(papers.join("notes.txt"))
    );
    assert_eq!(
        model.preview_column.as_ref().unwrap().path,
        papers.join("notes.txt")
    );
}

#[test]
fn test_a_column_rename_never_replaces_an_item_already_there() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut model = columns_model(root);
    rename(&mut model, root.join("docs"), "taken.txt");

    let task = update(&mut model, Message::CommitRename);
    common::finish_task(&mut model, task);

    assert!(root.join("docs/notes.txt").exists());
    assert_eq!(fs::read_to_string(root.join("taken.txt")).unwrap(), "t");
    assert_eq!(model.directory_columns[1].path, root.join("docs"));
}

#[test]
fn test_escape_cancels_a_column_rename() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut model = columns_model(root);
    rename(&mut model, root.join("docs/notes.txt"), "other.txt");

    let _ = update(&mut model, Message::CancelRename);

    assert!(model.rename_state.is_none());
    assert!(root.join("docs/notes.txt").exists());
    assert!(!root.join("docs/other.txt").exists());
}

#[test]
fn test_a_renamed_search_result_stays_in_the_results_and_selected() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut model = columns_model(root);
    let notes = root.join("docs/notes.txt");
    let renamed = root.join("docs/minutes.txt");
    model.search.root = root.to_path_buf();
    model.search.results = vec![entry(&root.join("docs")), entry(&notes)];
    model.selected_entries.insert(entry(&notes));
    model.anchor_entry = Some(entry(&notes));
    rename(&mut model, notes.clone(), "minutes.txt");

    let task = update(&mut model, Message::CommitRename);
    common::finish_task(&mut model, task);

    assert!(renamed.exists());
    let results: Vec<&Path> = model
        .search
        .results
        .iter()
        .map(|e| e.path.as_path())
        .collect();
    assert_eq!(results, [root.join("docs").as_path(), renamed.as_path()]);
    assert!(model.selected_entries.contains(&entry(&renamed)));
    assert!(!model.selected_entries.contains(&entry(&notes)));
    assert_eq!(model.anchor_entry.as_ref().unwrap().path, renamed);
}

#[test]
fn test_renaming_a_folder_moves_the_hits_inside_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut model = columns_model(root);
    model.search.results = vec![entry(&root.join("docs/notes.txt"))];
    rename(&mut model, root.join("docs"), "papers");

    let task = update(&mut model, Message::CommitRename);
    common::finish_task(&mut model, task);

    assert_eq!(model.search.results[0].path, root.join("papers/notes.txt"));
}
