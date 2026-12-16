mod common;

use fyndyr::app::message::InfoMessage;
use fyndyr::app::model::Fyndyr;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::file_systems::operations::FsError;
use fyndyr::message_handlers::info::update_info;
use fyndyr::message_handlers::mutations::{mutation_finished, MutationResult};
use fyndyr::services::persistence::database::schema::Schema;
use fyndyr::services::shutdown::ShutdownPhase;
use fyndyr::services::trash_restore::TrashDetails;
use fyndyr::ui::info::overlay::InfoOverlay;
use fyndyr::ui::jobs::state::JobContext;
use fyndyr::ui::path::info::PathInfo;
use std::collections::HashSet;
use std::path::PathBuf;

fn model() -> Fyndyr {
    Fyndyr {
        schema: Schema::in_memory().unwrap(),
        ..Default::default()
    }
}

#[test]
fn stale_metadata_results_cannot_replace_a_new_info_overlay() {
    let mut model = model();
    let old = model.info_load.advance();
    let current = model.info_load.advance();
    let path = PathBuf::from("/fixture/item");
    model.info_overlay = Some(InfoOverlay::Path(PathInfo {
        entry: FileSystemEntry::new(path.clone(), None),
        ..Default::default()
    }));
    let details = TrashDetails {
        original_path: PathBuf::from("/original/item"),
        deletion_date: "2026-10-29T13:14:15".into(),
    };
    for (generation, path) in [(old, path.clone()), (current, PathBuf::from("/other/item"))] {
        let _ = update_info(
            InfoMessage::TrashDetails {
                generation,
                path,
                result: Ok(details.clone()),
            },
            &mut model,
        );
        let Some(InfoOverlay::Path(info)) = &model.info_overlay else {
            panic!("missing overlay")
        };
        assert!(info.trash_details.is_none());
    }
    let _ = update_info(
        InfoMessage::TrashDetails {
            generation: current,
            path,
            result: Ok(details.clone()),
        },
        &mut model,
    );
    let Some(InfoOverlay::Path(info)) = &model.info_overlay else {
        panic!("missing overlay")
    };
    assert_eq!(
        info.trash_details.as_ref().unwrap().as_ref().unwrap(),
        &details
    );
    model.clear_info_overlays();
    let _ = update_info(
        InfoMessage::TrashDetails {
            generation: current,
            path: PathBuf::from("/fixture/item"),
            result: Ok(details),
        },
        &mut model,
    );
    assert!(model.info_overlay.is_none());
}

#[test]
fn batch_completion_keeps_failed_selection_and_cancels_quit_on_error() {
    let temp = tempfile::tempdir().unwrap();
    let mut model = model();
    model.active_entry = FileSystemEntry::new(temp.path().to_path_buf(), None);
    let good = FileSystemEntry::new(temp.path().join("good"), None);
    let bad = FileSystemEntry::new(temp.path().join("bad"), None);
    model.selected_entries.extend([good.clone(), bad.clone()]);
    model.anchor_entry = Some(good.clone());
    let context = JobContext {
        file_system: model.file_system.id(),
        folder: model.operation_folder().to_path_buf(),
        sidebar: model.selected_sidebar.clone(),
    };
    let id = model.shutdown.start_mutation().unwrap();
    model.shutdown.phase = ShutdownPhase::Waiting;
    let _ = mutation_finished(
        id,
        "Couldn't restore",
        context,
        Ok(MutationResult::Restored {
            paths: vec![good.path],
            errors: vec![FsError::unsupported(&bad.path, "Restore conflict")],
            is_empty: false,
        }),
        &mut model,
    );
    assert_eq!(model.selected_entries, HashSet::from([bad]));
    assert!(model.anchor_entry.is_none());
    assert_eq!(model.shutdown.phase, ShutdownPhase::Running);
    assert_eq!(model.shutdown.pending_mutations(), 0);
    assert!(!model.trash_is_empty);
    assert_eq!(model.toasts.items().len(), 1);
}

#[test]
fn late_restore_updates_trash_indicator_without_changing_new_selection() {
    let mut model = model();
    let context = JobContext {
        file_system: model.file_system.id(),
        folder: PathBuf::from("/old"),
        sidebar: model.selected_sidebar.clone(),
    };
    let keep = FileSystemEntry::new(PathBuf::from("/new/keep"), None);
    model.active_entry = FileSystemEntry::new(PathBuf::from("/new"), None);
    model.selected_entries.insert(keep.clone());
    let id = model.shutdown.start_mutation().unwrap();
    let _ = mutation_finished(
        id,
        "Couldn't restore",
        context,
        Ok(MutationResult::Restored {
            paths: vec![PathBuf::from("/old/item")],
            errors: vec![],
            is_empty: true,
        }),
        &mut model,
    );
    assert_eq!(model.selected_entries, HashSet::from([keep]));
    assert!(model.trash_is_empty);
}

#[cfg(target_os = "linux")]
#[test]
fn menu_freezes_multi_selection_and_rejects_nested_items() {
    use fyndyr::app::message::Message;
    use fyndyr::ui::context_menu::item::ContextMenuItem;
    // Only constructs paths; never touches the real Trash
    let files = fyndyr::utils::get_os_trash();
    let a = FileSystemEntry::new(files.join("fyndyr-fixture-a"), None);
    let b = FileSystemEntry::new(files.join("fyndyr-fixture-b"), None);
    let mut selected = HashSet::from([a.clone(), b.clone()]);
    let mut menu = vec![];
    fyndyr::ui::trash::context_menu::add_restore_action(&mut menu, &a, &selected);
    selected.clear();
    let ContextMenuItem::Action {
        action, enabled, ..
    } = &menu[0]
    else {
        panic!("missing action")
    };
    assert!(*enabled);
    let Message::RestoreTrash { paths } = action.as_ref() else {
        panic!("wrong action")
    };
    assert_eq!(paths, &vec![a.path.clone(), b.path]);
    menu.clear();
    fyndyr::ui::trash::context_menu::add_restore_action(
        &mut menu,
        &FileSystemEntry::new(a.path.join("child"), None),
        &selected,
    );
    let ContextMenuItem::Action { enabled, .. } = &menu[0] else {
        panic!("missing action")
    };
    assert!(!enabled);
}

#[test]
fn stale_or_remote_restore_messages_do_not_register_a_mutation() {
    use std::sync::Arc;
    let mut model = model();
    let _ =
        fyndyr::message_handlers::trash::restore_items(vec![PathBuf::from("/outside")], &mut model);
    assert_eq!(model.shutdown.pending_mutations(), 0);
    model.file_system = Arc::new(common::FaultyFs::remote());
    let _ = fyndyr::message_handlers::trash::restore_items(
        vec![fyndyr::utils::get_os_trash().join("item")],
        &mut model,
    );
    assert_eq!(model.shutdown.pending_mutations(), 0);
}
