mod common;
use fyndyr::app::{message::Message, model::Fyndyr};
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::message_handlers::{
    entry::new_file,
    mutations::{mutation_finished, MutationResult},
};
use fyndyr::services::persistence::database::schema::Schema;
use fyndyr::ui::jobs::state::JobContext;
use std::path::PathBuf;

#[test]
fn creating_a_file_waits_for_the_worker_task_to_run() {
    let dir = tempfile::tempdir().unwrap();
    let mut model = Fyndyr {
        schema: Schema::in_memory().unwrap(),
        active_entry: FileSystemEntry::new(dir.path().to_path_buf(), None),
        ..Default::default()
    };
    let task = new_file(&mut model);
    assert!(!dir.path().join("Untitled file").exists());
    common::finish_task(&mut model, task);
    assert!(dir.path().join("Untitled file").is_file());
    assert_eq!(
        model.anchor_entry.unwrap().path,
        dir.path().join("Untitled file")
    );
}

#[test]
fn late_creation_does_not_select_files_in_another_folder() {
    let mut model = Fyndyr {
        schema: Schema::in_memory().unwrap(),
        ..Default::default()
    };
    let context = JobContext {
        file_system: model.file_system.id(),
        folder: PathBuf::from("/old"),
        sidebar: model.selected_sidebar.clone(),
    };
    model.active_entry = FileSystemEntry::new(PathBuf::from("/new"), None);
    let keep = FileSystemEntry::new(PathBuf::from("/new/selected"), None);
    model.selected_entries.insert(keep.clone());
    let id = model.shutdown.start_mutation().unwrap();
    let _ = mutation_finished(
        id,
        "Couldn't create a file",
        context,
        Ok(MutationResult::Created(PathBuf::from("/old/created"))),
        &mut model,
    );
    assert_eq!(model.selected_entries.len(), 1);
    assert!(model.selected_entries.contains(&keep));
}

#[test]
fn worker_failure_is_reported_after_navigation() {
    let mut model = Fyndyr {
        schema: Schema::in_memory().unwrap(),
        ..Default::default()
    };
    let context = JobContext {
        file_system: model.file_system.id(),
        folder: PathBuf::from("/old"),
        sidebar: model.selected_sidebar.clone(),
    };
    let id = model.shutdown.start_mutation().unwrap();
    let message = Message::MutationFinished {
        id,
        title: "Couldn't rename",
        context,
        result: Err(fyndyr::file_systems::operations::FsError::unsupported(
            std::path::Path::new("/old/file"),
            "rename",
        )),
    };
    let _ = fyndyr::app::update::update(&mut model, message);
    assert_eq!(model.toasts.items().len(), 1);
}
