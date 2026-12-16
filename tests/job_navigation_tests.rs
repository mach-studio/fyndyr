mod common;

use common::FaultyFs;
use fyndyr::app::model::Fyndyr;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::message_handlers::jobs::job_finished;
use fyndyr::message_handlers::trash::refresh_trash;
use fyndyr::services::file_ops::execute::TransferReport;
use fyndyr::ui::jobs::state::{JobContext, JobKind};
use fyndyr::ui::sidebar::selection::SidebarSelection;
use fyndyr::ui::trash::sidebar_item::TrashSidebarItem;
use std::path::PathBuf;
use std::sync::{Arc, Once};

fn model() -> Fyndyr {
    static DATA_HOME: Once = Once::new();
    DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
    Fyndyr::default()
}

fn entry(path: &str) -> FileSystemEntry {
    FileSystemEntry::new(PathBuf::from(path), None)
}

fn start(model: &mut Fyndyr, kind: JobKind) -> u64 {
    let context = JobContext {
        file_system: model.file_system.id(),
        folder: model.active_entry.path.clone(),
        sidebar: model.selected_sidebar.clone(),
    };
    model
        .jobs
        .start_in_context(kind, "Test job".into(), context)
        .0
}

#[test]
fn paste_completion_preserves_another_folders_selection() {
    let mut model = model();
    model.active_entry = entry("/a");
    let id = start(&mut model, JobKind::Paste);
    model.active_entry = entry("/b");
    model.selected_entries.insert(entry("/b/keep"));
    let selected = model.selected_entries.clone();
    let generation = model.folder_load.advance();
    let _ = job_finished(
        id,
        TransferReport {
            created: vec![PathBuf::from("/a/copied")],
            ..Default::default()
        },
        &mut model,
    );
    assert_eq!(model.selected_entries, selected);
    assert!(model.folder_load.is_current(generation));
    assert!(model.jobs.is_empty());
}

#[test]
fn delete_completion_preserves_selection_after_switching_hosts() {
    let mut model = model();
    model.file_system = Arc::new(FaultyFs::remote());
    model.active_entry = entry("/same/path");
    let id = start(&mut model, JobKind::Delete);
    model.file_system = Arc::new(FaultyFs::remote());
    model.selected_entries.insert(entry("/same/path/keep"));
    let selected = model.selected_entries.clone();
    let _ = job_finished(id, TransferReport::default(), &mut model);
    assert_eq!(model.selected_entries, selected);
}

#[test]
fn paste_completion_selects_only_outputs_in_the_current_folder() {
    let mut model = model();
    model.active_entry = entry("/a");
    let id = start(&mut model, JobKind::Paste);
    let _ = job_finished(
        id,
        TransferReport {
            created: vec![
                PathBuf::from("/a/copied"),
                PathBuf::from("/elsewhere/archive"),
            ],
            ..Default::default()
        },
        &mut model,
    );
    assert_eq!(model.selected_entries.len(), 1);
    assert!(model.selected_entries.contains(&entry("/a/copied")));
}

#[test]
fn completion_does_not_clear_selection_on_another_sidebar_surface() {
    let mut model = model();
    let id = start(&mut model, JobKind::Delete);
    model.selected_sidebar = SidebarSelection::Network;
    model.selected_entries.insert(entry("/keep"));
    let selected = model.selected_entries.clone();
    let _ = job_finished(id, TransferReport::default(), &mut model);
    assert_eq!(model.selected_entries, selected);
}

#[test]
fn entering_trash_leaves_the_remote_filesystem_and_invalidates_old_columns() {
    let dir = tempfile::tempdir().unwrap();
    let mut model = model();
    model.file_system = Arc::new(FaultyFs::remote());
    assert!(!model.file_system.is_local());
    model.host_ip = "192.0.2.1".into();
    model.selected_entries.insert(entry("/remote/selected"));
    model.anchor_entry = Some(entry("/remote/selected"));
    model.preview_column = Some(entry("/remote/preview"));
    model
        .expanded_entries
        .insert(PathBuf::from("/remote/expanded"));
    model.select_first_column = Some(PathBuf::from("/remote/column"));
    let generation = model.column_load.advance();
    let _ = refresh_trash(
        TrashSidebarItem::from_path(dir.path().to_path_buf()),
        &mut model,
    );
    assert!(model.file_system.is_local());
    assert_eq!(model.host_ip, "127.0.0.1");
    assert_eq!(model.selected_sidebar, SidebarSelection::Trash);
    assert_eq!(model.active_entry.path, dir.path());
    assert!(model.selected_entries.is_empty());
    assert!(model.anchor_entry.is_none());
    assert!(model.preview_column.is_none());
    assert!(model.directory_columns.is_empty());
    assert!(model.expanded_entries.is_empty());
    assert!(model.select_first_column.is_none());
    assert!(!model.column_load.is_current(generation));
}

#[test]
fn incomplete_move_keeps_the_source_selected_and_explains_the_copy() {
    use fyndyr::file_systems::operations::{FsError, FsErrorKind};
    let mut model = model();
    model.active_entry = entry("/source");
    model.selected_entries.insert(entry("/source/keep"));
    let selected = model.selected_entries.clone();
    let id = start(&mut model, JobKind::Move);
    let _ = job_finished(
        id,
        TransferReport {
            created: vec![PathBuf::from("/destination/keep")],
            errors: vec![FsError::new(
                FsErrorKind::SourceRetained,
                std::path::Path::new("/source/keep"),
                "Move incomplete: copied /source/keep to /destination/keep; source kept",
            )],
            ..Default::default()
        },
        &mut model,
    );

    assert_eq!(model.selected_entries, selected);
    assert!(model.jobs.is_empty());
    assert!(model.toasts.items().iter().any(|toast| {
        toast.body.contains("/source/keep") && toast.body.contains("/destination/keep")
    }));
}
