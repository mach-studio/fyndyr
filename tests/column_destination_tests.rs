mod common;
use fyndyr::app::model::Fyndyr;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::message_handlers::entry::new_folder;
use fyndyr::services::persistence::database::schema::Schema;
use fyndyr::ui::path::column::directory_column::DirectoryColumn;
use fyndyr::ui::path::path_type::PathType;
use std::fs;

#[test]
fn new_folder_targets_the_deepest_open_column() {
    let dir = tempfile::tempdir().unwrap();
    let child = dir.path().join("child");
    fs::create_dir(&child).unwrap();
    let mut model = Fyndyr {
        schema: Schema::in_memory().unwrap(),
        path_type: PathType::Column,
        active_entry: FileSystemEntry::new(dir.path().to_path_buf(), None),
        directory_columns: vec![
            DirectoryColumn {
                path: dir.path().to_path_buf(),
                ..Default::default()
            },
            DirectoryColumn {
                path: child.clone(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert_eq!(model.operation_folder(), child);
    let task = new_folder(&mut model);
    assert!(!child.join("Untitled folder").exists());
    common::finish_task(&mut model, task);
    assert!(child.join("Untitled folder").is_dir());
    assert!(!dir.path().join("Untitled folder").exists());
    assert_eq!(model.directory_columns.len(), 2);
    model.path_type = PathType::List;
    assert_eq!(model.operation_folder(), dir.path());
}
