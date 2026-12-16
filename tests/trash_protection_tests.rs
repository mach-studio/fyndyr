mod common;

use common::FaultyFs;
use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::file_systems::local::FileSystemLocal;
use fyndyr::file_systems::operations::{FileSystem, FsErrorKind};
use fyndyr::file_systems::tagged_entries::TaggedEntries;
use fyndyr::message_handlers::context_menu::open_context_menu;
use fyndyr::message_handlers::drop::{
    accepts_drop, drop_into, entry_drop_folder, path_segment_released,
};
use fyndyr::message_handlers::entry::{copy_item, entry_pressed, paste_item};
use fyndyr::services::drag_and_drop::payload::DragPayload;
use fyndyr::services::drag_and_drop::shared::drag_pressed;
use fyndyr::services::drag_and_drop::state::DragState;
use fyndyr::services::file_ops::plan::TransferSource;
use fyndyr::services::operations::file_job::job::{Destination, FileJob};
use fyndyr::services::persistence::database::schema::Schema;
use fyndyr::services::rename_state::RenameState;
use fyndyr::services::rename_target::RenameTarget;
use fyndyr::services::trash_protection::TrashProtection;
use fyndyr::ui::context_menu::item::ContextMenuItem;
use fyndyr::ui::context_menu::target::ContextMenuTarget;
use fyndyr::ui::path::path_type::PathType;
use fyndyr::ui::sidebar::selection::SidebarSelection;
use iced::Point;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

struct Fixture {
    _root: tempfile::TempDir,
    files: PathBuf,
    outside: PathBuf,
    policy: TrashProtection,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("trash");
        let files = if cfg!(target_os = "linux") {
            bin.join("files")
        } else {
            bin
        };
        fs::create_dir_all(&files).unwrap();
        if cfg!(target_os = "linux") {
            let info = files.parent().unwrap().join("info");
            fs::create_dir(&info).unwrap();
            fs::write(
                info.join("item.trashinfo"),
                "[Trash Info]\nPath=/original/item\n",
            )
            .unwrap();
        }
        fs::write(files.join("item"), b"keep me").unwrap();
        let outside = root.path().join("outside");
        fs::create_dir(&outside).unwrap();
        let policy = TrashProtection::from_files(files.clone());
        Self {
            _root: root,
            files,
            outside,
            policy,
        }
    }

    fn item(&self) -> FileSystemEntry {
        let path = self.files.join("item");
        FileSystemEntry::from_local(path.clone(), fs::symlink_metadata(path).unwrap())
    }

    fn model(&self) -> Fyndyr {
        Fyndyr {
            schema: Schema::in_memory().unwrap(),
            // Even a failing test must never use the real Trash
            file_system: Arc::new(FaultyFs::local()),
            selected_sidebar: SidebarSelection::Trash,
            active_entry: FileSystemEntry::from_local(
                self.files.clone(),
                fs::metadata(&self.files).unwrap(),
            ),
            ..Default::default()
        }
    }
}

#[test]
fn payload_and_new_destinations_are_protected_but_other_folders_are_writable() {
    let f = Fixture::new();
    let local = FileSystemLocal::new();
    assert_eq!(
        f.policy
            .check_entry(&local, &f.files.join("item"))
            .unwrap_err()
            .kind,
        FsErrorKind::Unsupported
    );
    assert!(f
        .policy
        .check_target(&local, &f.files.join("new-file"))
        .is_err());
    assert!(f
        .policy
        .check_target(&local, &f.files.join("sub/../new-file"))
        .is_err());
    assert!(f.policy.check_removal(&local, &f.files).is_err());
    assert!(f
        .policy
        .check_removal(&local, f.files.parent().unwrap())
        .is_err());
    assert!(f.policy.check_target(&local, &f.outside).is_ok());
    assert!(f
        .policy
        .check_target(&local, &f.outside.join("trash-lookalike/new-file"))
        .is_ok());
}

#[cfg(target_os = "linux")]
#[test]
fn the_sibling_info_directory_is_protected_too() {
    let f = Fixture::new();
    let local = FileSystemLocal::new();
    let info = f.files.parent().unwrap().join("info");
    assert!(f.policy.check_target(&local, &info).is_err());
    assert!(f
        .policy
        .check_entry(&local, &info.join("item.trashinfo"))
        .is_err());
}

#[cfg(unix)]
#[test]
fn aliases_cannot_be_used_to_write_into_trash_but_alias_entries_are_distinct() {
    let f = Fixture::new();
    let local = FileSystemLocal::new();
    let alias = f.outside.join("alias");
    std::os::unix::fs::symlink(&f.files, &alias).unwrap();
    assert!(f.policy.check_target(&local, &alias).is_err());
    assert!(f
        .policy
        .check_target(&local, &alias.join("new-file"))
        .is_err());
    assert!(f.policy.check_entry(&local, &alias.join("item")).is_err());
    assert!(f.policy.check_removal(&local, &alias.join("item")).is_err());
    // Removing or renaming the final link itself doesn't touch a Trash entry
    assert!(f.policy.check_removal(&local, &alias).is_ok());
}

#[cfg(unix)]
#[test]
fn a_symlink_used_as_the_bin_root_still_protects_the_actual_bin() {
    let f = Fixture::new();
    let local = FileSystemLocal::new();
    let alias = f.outside.join("bin-alias");
    let (target, alias_files) = if cfg!(target_os = "linux") {
        (f.files.parent().unwrap(), alias.join("files"))
    } else {
        (f.files.as_path(), alias.clone())
    };
    std::os::unix::fs::symlink(target, &alias).unwrap();
    let policy = TrashProtection::from_files(alias_files);
    assert!(policy.check_target(&local, &f.files).is_err());
    assert!(policy.check_entry(&local, &f.files.join("item")).is_err());
}

#[test]
fn an_identical_path_on_a_remote_host_is_not_this_computers_trash() {
    let f = Fixture::new();
    let remote = FaultyFs::remote();
    assert!(f.policy.check_target(&remote, &f.files).is_ok());
    assert!(f
        .policy
        .check_removal(&remote, &f.files.join("item"))
        .is_ok());
}

#[test]
fn a_missing_bin_does_not_disable_normal_operations() {
    let f = Fixture::new();
    let policy = TrashProtection::from_files(f.outside.join("not-created/files"));
    assert!(policy
        .check_target(&FileSystemLocal::new(), &f.outside.join("ordinary"))
        .is_ok());
}

fn source(path: PathBuf) -> TransferSource {
    TransferSource {
        path,
        is_dir: false,
    }
}

#[test]
fn worker_job_validation_rejects_every_ordinary_trash_mutation() {
    let f = Fixture::new();
    let local: Arc<dyn FileSystem> = Arc::new(FileSystemLocal::new());
    let outside_file = f.outside.join("normal");
    fs::write(&outside_file, b"normal").unwrap();
    let jobs = [
        FileJob::Copy {
            from: local.clone(),
            to: local.clone(),
            sources: vec![source(outside_file.clone())],
            destination: Destination::Into(f.files.clone()),
        },
        FileJob::Copy {
            from: local.clone(),
            to: local.clone(),
            sources: vec![source(f.files.join("item"))],
            destination: Destination::Duplicate,
        },
        FileJob::Move {
            fs: local.clone(),
            sources: vec![source(f.files.join("item"))],
            folder: f.outside.clone(),
        },
        FileJob::Move {
            fs: local.clone(),
            sources: vec![source(outside_file)],
            folder: f.files.clone(),
        },
        FileJob::Delete {
            fs: local.clone(),
            paths: vec![f.files.join("item")],
        },
        FileJob::Compress {
            fs: local.clone(),
            paths: vec![f.files.join("item")],
            folder: f.files.clone(),
        },
        FileJob::Download {
            from: local,
            path: f.outside.join("normal"),
            cache: f.files.clone(),
            to: f.files.join("downloaded"),
        },
    ];
    for job in jobs {
        assert_eq!(
            job.check_trash(&f.policy).unwrap_err().kind,
            FsErrorKind::Unsupported
        );
    }
    assert_eq!(fs::read(f.files.join("item")).unwrap(), b"keep me");
    assert!(!f.files.join("downloaded").exists());
}

#[test]
fn worker_job_validation_allows_a_separate_copy_out_of_trash() {
    let f = Fixture::new();
    let local: Arc<dyn FileSystem> = Arc::new(FileSystemLocal::new());
    let job = FileJob::Copy {
        from: local.clone(),
        to: local,
        sources: vec![source(f.files.join("item"))],
        destination: Destination::Into(f.outside.clone()),
    };
    assert!(job.check_trash(&f.policy).is_ok());
}

fn enabled_for(items: &[ContextMenuItem], predicate: impl Fn(&Message) -> bool) -> Option<bool> {
    items.iter().find_map(|item| match item {
        ContextMenuItem::Action {
            action, enabled, ..
        } if predicate(action) => Some(*enabled),
        _ => None,
    })
}

#[test]
fn all_three_view_menus_disable_mutations_and_keep_copy_and_info() {
    let f = Fixture::new();
    for view in [PathType::List, PathType::Icon, PathType::Column] {
        let mut model = f.model();
        model.path_type = view;
        let _ = open_context_menu(ContextMenuTarget::Entry(f.item()), &mut model);
        let items = &model.context_menu_state.as_ref().unwrap().items;
        for predicate in [
            (|m: &Message| matches!(m, Message::StartRename { .. })) as fn(&Message) -> bool,
            |m| matches!(m, Message::Duplicate),
            |m| matches!(m, Message::Compress { .. }),
            |m| matches!(m, Message::PasteItem),
            |m| matches!(m, Message::Trash),
            |m| matches!(m, Message::OpenEntry { .. }),
        ] {
            assert_eq!(enabled_for(items, predicate), Some(false));
        }
        assert_eq!(
            enabled_for(items, |m| matches!(m, Message::CopyItem)),
            Some(true)
        );
        assert_eq!(
            enabled_for(items, |m| matches!(m, Message::Info(_))),
            Some(true)
        );
        let _ = open_context_menu(
            ContextMenuTarget::Background(model.active_entry.clone()),
            &mut model,
        );
        let items = &model.context_menu_state.as_ref().unwrap().items;
        assert_eq!(
            enabled_for(items, |m| matches!(m, Message::NewFile)),
            Some(false)
        );
        assert_eq!(
            enabled_for(items, |m| matches!(m, Message::NewFolder)),
            Some(false)
        );
        assert_eq!(
            enabled_for(items, |m| matches!(m, Message::PasteItem)),
            Some(false)
        );
    }
}

#[test]
fn empty_trash_still_has_its_dedicated_enabled_action() {
    let f = Fixture::new();
    let mut model = f.model();
    let item = model.trash_item.clone();
    let _ = open_context_menu(ContextMenuTarget::Trash(item), &mut model);
    assert_eq!(
        enabled_for(&model.context_menu_state.unwrap().items, |m| matches!(
            m,
            Message::EmptyTrash
        )),
        Some(true)
    );
}

#[test]
fn direct_messages_cannot_schedule_mutations_even_with_a_stale_clipboard_or_rename() {
    let f = Fixture::new();
    let messages = [
        Message::NewFile,
        Message::NewFolder,
        Message::PasteItem,
        Message::Duplicate,
        Message::Compress { entry: f.item() },
        Message::Trash,
        Message::StartRename {
            target: RenameTarget::Path(f.files.join("item")),
        },
        Message::CommitRename,
    ];
    for message in messages {
        let mut model = f.model();
        model.selected_entries.insert(f.item());
        model.clipboard = Some(TaggedEntries::new(model.file_system.clone(), [f.item()]));
        model.rename_state = Some(RenameState {
            target: RenameTarget::Path(f.files.join("item")),
            text: "changed".into(),
        });
        let task = update(&mut model, message);
        assert!(model.jobs.is_empty());
        assert_eq!(model.shutdown.pending_mutations(), 0);
        assert!(model.confirm_dialog.is_none());
        common::finish_task(&mut model, task);
        assert_eq!(fs::read(f.files.join("item")).unwrap(), b"keep me");
        assert!(!f.files.join("changed").exists());
        assert_eq!(fs::read_dir(&f.files).unwrap().count(), 1);
    }
}

#[test]
fn entry_presses_select_normally_but_do_not_start_a_drag() {
    let f = Fixture::new();
    let mut model = f.model();
    let _ = entry_pressed(f.item(), &mut model);
    assert!(model.selected_entries.contains(&f.item()));
    assert!(model.drag_state.is_none());
    let payload = DragPayload::Entries {
        items: TaggedEntries::new(model.file_system.clone(), [f.item()]),
    };
    assert!(drag_pressed(payload, &mut model).is_err());
}

#[test]
fn direct_and_breadcrumb_drops_do_not_schedule_file_jobs_in_trash() {
    let f = Fixture::new();
    let mut model = f.model();
    let items = TaggedEntries::new(model.file_system.clone(), [f.item()]);
    model.drag_state = Some(DragState::Active {
        payload: DragPayload::Entries {
            items: items.clone(),
        },
        cursor_position: Point::new(0.0, 0.0),
    });
    assert!(!accepts_drop(&f.outside, &model));
    assert!(entry_drop_folder(&f.item(), &model).is_none());
    let _ = path_segment_released(f.outside.clone(), &mut model);
    let _ = drop_into(items, f.outside.clone(), &mut model);
    assert!(model.jobs.is_empty());
    assert_eq!(model.shutdown.pending_mutations(), 0);
    assert_eq!(fs::read(f.files.join("item")).unwrap(), b"keep me");
}

#[test]
fn copy_then_paste_elsewhere_keeps_the_trash_entry_and_metadata() {
    let f = Fixture::new();
    let mut model = f.model();
    model.selected_entries.insert(f.item());
    let _ = copy_item(&mut model);
    model.selected_sidebar = SidebarSelection::Favorite(0);
    model.active_entry =
        FileSystemEntry::from_local(f.outside.clone(), fs::metadata(&f.outside).unwrap());
    let task = paste_item(&mut model);
    assert_eq!(model.jobs.items().len(), 1);
    common::finish_task(&mut model, task);
    assert!(model.jobs.is_empty());
    assert_eq!(fs::read(f.outside.join("item")).unwrap(), b"keep me");
    assert_eq!(fs::read(f.files.join("item")).unwrap(), b"keep me");
    if cfg!(target_os = "linux") {
        assert_eq!(
            fs::read_to_string(f.files.parent().unwrap().join("info/item.trashinfo")).unwrap(),
            "[Trash Info]\nPath=/original/item\n"
        );
    }
}

#[cfg(unix)]
#[test]
fn case_aliases_are_protected_when_the_filesystem_supports_them() {
    let f = Fixture::new();
    let alias = f.files.with_file_name(
        f.files
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_uppercase(),
    );
    if fs::symlink_metadata(&alias).is_err() {
        eprintln!("Case-alias test skipped: temporary filesystem is case sensitive");
        return;
    }
    let local = FileSystemLocal::new();
    assert!(f.policy.check_target(&local, &alias).is_err());
    assert!(f.policy.check_entry(&local, &alias.join("item")).is_err());
}

#[test]
fn policy_refusal_never_becomes_a_permanent_delete_confirmation() {
    use fyndyr::message_handlers::trash::trash_items;
    // FaultyFs has no trash backend
    let filesystem: Arc<dyn FileSystem> = Arc::new(FaultyFs::local());
    let items = TaggedEntries::new(
        filesystem,
        [FileSystemEntry::new(
            fyndyr::utils::get_os_trash().join("policy-test-item"),
            None,
        )],
    );

    let mut model = Fyndyr::default();
    let task = trash_items(items, &mut model);
    common::finish_task(&mut model, task);
    assert!(
        model.confirm_dialog.is_none(),
        "policy refusal must not offer permanent deletion"
    );
    let toasts = model.toasts.items();
    assert_eq!(toasts.len(), 1);
    assert_eq!(toasts[0].title, "Couldn't move to Trash");
}
