mod common;

use common::FaultyFs;
use fyndyr::app::model::Fyndyr;
use fyndyr::file_systems::entry::*;
use fyndyr::file_systems::local::*;
use fyndyr::file_systems::operations::*;
use fyndyr::file_systems::tagged_entries::*;
use fyndyr::message_handlers::trash::trash_items;
use fyndyr::services::file_ops::progress::*;
use fyndyr::ui::confirm_dialog::state::*;
use fyndyr::ui::jobs::state::*;
use fyndyr::ui::toast::state::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn entry(path: &Path) -> FileSystemEntry {
    FileSystemEntry::from_local(path.to_path_buf(), fs::metadata(path).unwrap())
}

fn error(kind: FsErrorKind, path: &str, message: &str) -> FsError {
    FsError::new(kind, Path::new(path), message)
}

#[test]
fn test_tagged_entries_know_their_file_system() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["b.txt", "a.txt"] {
        fs::write(dir.path().join(name), name).unwrap();
    }
    let local: Arc<dyn FileSystem> = Arc::new(FileSystemLocal::new());
    let remote: Arc<dyn FileSystem> = Arc::new(FaultyFs::remote());
    let items = TaggedEntries::new(
        local.clone(),
        [
            entry(&dir.path().join("b.txt")),
            entry(&dir.path().join("a.txt")),
        ],
    );

    assert!(items.is_on(local.as_ref()));
    assert!(
        items.is_on(&FileSystemLocal::new()),
        "all local file systems are one"
    );
    assert!(!items.is_on(remote.as_ref()));
    assert_eq!(
        items.paths(),
        [dir.path().join("a.txt"), dir.path().join("b.txt")],
        "kept in path order"
    );
    assert!(format!("{items:?}").contains("Local"));
}

#[test]
fn test_two_remote_hosts_are_different_file_systems() {
    let one = FaultyFs::remote();
    let other = FaultyFs::remote();
    assert_ne!(one.id(), other.id());
    assert!(!one.is_local());
}

#[test]
fn test_paste_on_the_same_file_system_still_refuses_into_itself() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Photos");
    fs::create_dir(&folder).unwrap();
    let local: Arc<dyn FileSystem> = Arc::new(FileSystemLocal::new());
    let clipboard = TaggedEntries::new(local.clone(), [entry(&folder)]);

    let report = clipboard
        .copy_into(local, folder.clone())
        .run(&CancelFlag::new(), |_| {});

    assert_eq!(report.errors[0].kind, FsErrorKind::IntoItself);
    assert!(fs::read_dir(&folder).unwrap().next().is_none());
}

#[test]
fn test_toasts_are_capped_and_dismissable() {
    let mut toasts = Toasts::default();
    let ids: Vec<u64> = (0..5)
        .map(|n| toasts.push(ToastKind::Info, format!("t{n}"), ""))
        .collect();
    assert_eq!(toasts.items().len(), MAX_TOASTS);
    assert_eq!(toasts.items()[0].title, "t2", "the oldest make way");

    toasts.dismiss(ids[3]);
    let titles: Vec<_> = toasts.items().iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, ["t2", "t4"]);
    toasts.dismiss(ids[0]);
    assert_eq!(toasts.items().len(), 2);
}

#[test]
fn test_no_errors_no_toast() {
    let mut toasts = Toasts::default();
    assert_eq!(toasts.errors("Couldn't paste", &[]), None);
    assert!(toasts.items().is_empty());
}

#[test]
fn test_error_toast_names_the_item_not_the_path() {
    let mut toasts = Toasts::default();
    toasts.errors(
        "Couldn't paste",
        &[error(
            FsErrorKind::IntoItself,
            "/home/me/Photos",
            "can't be copied or moved into itself (/home/me/Photos)",
        )],
    );
    let toast = &toasts.items()[0];
    assert_eq!(toast.kind, ToastKind::Error);
    assert_eq!(toast.title, "Couldn't paste");
    assert_eq!(
        toast.body,
        "\u{201c}Photos\u{201d} can't be copied into itself."
    );
}

#[test]
fn test_error_descriptions() {
    let cases = [
        (
            error(FsErrorKind::AlreadyExists, "/a/b.txt", "already exists"),
            "An item named \u{201c}b.txt\u{201d} already exists.",
        ),
        (
            error(
                FsErrorKind::InvalidName,
                "/a/b.txt",
                "a name can't contain \"/\"",
            ),
            "\u{201c}b.txt\u{201d}: A name can't contain \"/\".",
        ),
        (
            error(
                FsErrorKind::Unsupported,
                "/a/link",
                "Copying symbolic links on remote hosts is not supported here",
            ),
            "Copying symbolic links on remote hosts is not supported here.",
        ),
        (
            error(FsErrorKind::PermissionDenied, "/a/c", "denied"),
            "You don't have permission to access \u{201c}c\u{201d}.",
        ),
    ];
    for (error, expected) in cases {
        assert_eq!(describe_error(&error), expected);
    }
}

#[test]
fn test_several_errors_show_the_first_and_a_count() {
    let errors = [
        error(FsErrorKind::NotFound, "/a/x", "gone"),
        error(FsErrorKind::NotFound, "/a/y", "gone"),
        error(FsErrorKind::NotFound, "/a/z", "gone"),
    ];
    assert_eq!(
        describe_errors(&errors),
        "\u{201c}x\u{201d} couldn't be found. And 2 more."
    );
}

#[test]
fn test_jobs_are_tracked_until_they_finish() {
    let mut jobs = Jobs::default();
    let (first, first_cancel) = jobs.start(JobKind::Paste, "Copying".into());
    let (second, _) = jobs.start(JobKind::Delete, "Deleting".into());
    assert_ne!(first, second);
    assert!(jobs.items()[0].progress.preparing);

    let progress = JobProgress {
        bytes_total: 10,
        bytes_done: 5,
        ..Default::default()
    };
    jobs.update(first, progress.clone());
    assert_eq!(jobs.items()[0].progress, progress);

    assert!(jobs.cancel(first));
    assert!(first_cancel.is_cancelled(), "the worker's flag is set");
    assert!(jobs.items()[0].is_cancelling());
    assert!(!jobs.items()[1].is_cancelling());

    let finished = jobs.finish(first).unwrap();
    assert_eq!(finished.kind, JobKind::Paste);
    assert!(jobs.finish(first).is_none());
    assert!(!jobs.cancel(first), "a finished job can't be cancelled");
    assert_eq!(jobs.items().len(), 1);
}

#[test]
fn test_job_titles() {
    let one = ["a.txt".to_string()];
    let many = ["a".to_string(), "b".to_string(), "c".to_string()];
    let target = Path::new("/home/me/Target");
    assert_eq!(
        JobKind::Paste.title(&one, Some(target)),
        "Copying \u{201c}a.txt\u{201d} to \u{201c}Target\u{201d}"
    );
    assert_eq!(
        JobKind::Drop.title(&many, Some(target)),
        "Copying 3 items to \u{201c}Target\u{201d}"
    );
    assert_eq!(
        JobKind::Duplicate.title(&one, None),
        "Duplicating \u{201c}a.txt\u{201d}"
    );
    assert_eq!(JobKind::Delete.title(&many, None), "Deleting 3 items");
    assert_eq!(JobKind::Drop.failure_title(), "Couldn't copy");
}

#[test]
fn test_progress_text_and_fraction() {
    let mut progress = JobProgress {
        preparing: true,
        ..Default::default()
    };
    assert_eq!(progress_text(&progress), "Preparing\u{2026}");
    assert_eq!(progress.fraction(), 0.0);

    progress.preparing = false;
    progress.bytes_total = 300_000_000;
    progress.bytes_done = 75_000_000;
    assert_eq!(progress_text(&progress), "75.00 MB of 300.00 MB");
    assert_eq!(progress.fraction(), 0.25);

    let progress = JobProgress {
        items_total: 10,
        items_done: 4,
        ..Default::default()
    };
    assert_eq!(progress_text(&progress), "4 of 10 items");
    assert_eq!(progress.fraction(), 0.4);
}

#[test]
fn test_remote_trash_asks_before_deleting_and_touches_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("report.pdf");
    fs::write(&file, "keep until confirmed").unwrap();
    let items = TaggedEntries::new(Arc::new(FaultyFs::remote()), [entry(&file)]);

    let mut model = Fyndyr::default();
    let task = trash_items(items, &mut model);
    common::finish_task(&mut model, task);
    let Some(dialog) = model.confirm_dialog.take() else {
        panic!("a remote host has no trash: must ask first");
    };
    assert!(file.exists());
    assert!(model.toasts.items().is_empty());
    assert_eq!(
        dialog.title,
        "Are you sure you want to delete \u{201c}report.pdf\u{201d}?"
    );
    assert_eq!(
        dialog.message,
        "This item will be deleted immediately. You can\u{2019}t undo this action."
    );
    assert_eq!(dialog.confirm_label, "Delete");
    assert!(dialog.destructive);

    let ConfirmAction::DeletePermanently(items) = dialog.accept() else {
        panic!("not a delete")
    };
    assert_eq!(items.paths(), vec![file.clone()]);
    let report = items.delete().run(&CancelFlag::new(), |_| {});
    assert!(report.errors.is_empty());
    assert!(!file.exists());
}

#[test]
fn test_dialog_wording_for_several_items() {
    let dir = tempfile::tempdir().unwrap();
    let paths: Vec<PathBuf> = ["a", "b"].iter().map(|n| dir.path().join(n)).collect();
    for path in &paths {
        fs::write(path, "x").unwrap();
    }
    let items = TaggedEntries::new(Arc::new(FaultyFs::remote()), paths.iter().map(|p| entry(p)));
    let dialog = ConfirmDialog::delete_permanently(items);
    assert_eq!(
        dialog.title,
        "Are you sure you want to delete these 2 items?"
    );
    assert!(dialog.message.starts_with("These items"));
}

#[test]
fn test_trash_with_nothing_selected_does_nothing() {
    let items = TaggedEntries::new(Arc::new(FaultyFs::remote()), []);
    let mut model = Fyndyr::default();
    let task = trash_items(items, &mut model);
    common::finish_task(&mut model, task);
    assert!(model.confirm_dialog.is_none());
    assert!(model.toasts.items().is_empty());
}
