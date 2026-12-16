use fyndyr::file_systems::local::*;
use fyndyr::file_systems::operations::*;
use fyndyr::services::file_ops::execute::*;
use fyndyr::services::file_ops::plan::*;
use fyndyr::services::file_ops::progress::*;
use std::fs;
use std::path::{Path, PathBuf};

fn folder_source(path: &Path) -> TransferSource {
    TransferSource {
        path: path.to_path_buf(),
        is_dir: true,
    }
}

/// Returns a folder with an unreadable file, or `None` where permissions aren't enforced (as for root).
#[cfg(unix)]
fn unreadable_folder(dir: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let folder = dir.join("locked");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("inside.txt"), "x").unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read_dir(&folder).is_ok() {
        eprintln!("permissions aren't enforced for this user: skipped");
        return None;
    }
    Some(folder)
}

#[cfg(unix)]
fn unlock(folder: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(folder, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn test_a_cancelled_failure_is_a_cancel() {
    let report = TransferReport::stopped(FsError::cancelled(Path::new("/x")));

    assert!(report.cancelled);
    assert!(report.errors.is_empty());
}

#[test]
fn test_another_failure_is_reported_with_its_kind() {
    let error = FsError::new(FsErrorKind::PermissionDenied, Path::new("/x"), "denied");

    let report = TransferReport::stopped(error.clone());

    assert!(!report.cancelled);
    assert_eq!(report.errors, [error]);
}

#[test]
fn test_cancelling_before_a_copy_starts_is_a_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Folder");
    fs::create_dir(&folder).unwrap();
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();
    let cancel = CancelFlag::new();
    cancel.cancel();

    let local = FileSystemLocal::new();
    let report = run_transfer(
        &local,
        &local,
        &[folder_source(&folder)],
        Transfer::CopyInto(&dest),
        &cancel,
        |_| {},
    );

    assert!(report.cancelled);
    assert!(report.errors.is_empty());
    assert!(report.created.is_empty());
}

#[cfg(unix)]
#[test]
fn test_an_unreadable_folder_fails_a_copy_without_a_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let Some(locked) = unreadable_folder(dir.path()) else {
        return;
    };
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();

    let local = FileSystemLocal::new();
    let report = run_transfer(
        &local,
        &local,
        &[folder_source(&locked)],
        Transfer::CopyInto(&dest),
        &CancelFlag::new(),
        |_| {},
    );
    unlock(&locked);

    assert!(!report.cancelled);
    let kinds: Vec<FsErrorKind> = report.errors.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [FsErrorKind::PermissionDenied]);
    assert!(!dest.join("locked").exists(), "the partial copy is removed");
}

#[cfg(unix)]
#[test]
fn test_an_unreadable_folder_fails_a_delete_without_a_cancel() {
    let dir = tempfile::tempdir().unwrap();
    let Some(locked) = unreadable_folder(dir.path()) else {
        return;
    };

    let report = run_delete(
        &FileSystemLocal::new(),
        std::slice::from_ref(&locked),
        &CancelFlag::new(),
        |_| {},
    );
    unlock(&locked);

    assert!(!report.cancelled);
    let kinds: Vec<FsErrorKind> = report.errors.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [FsErrorKind::PermissionDenied]);
    assert!(locked.join("inside.txt").exists());
}

#[test]
fn test_cancelling_before_a_delete_starts_deletes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("keep.txt");
    fs::write(&file, "x").unwrap();
    let cancel = CancelFlag::new();
    cancel.cancel();

    let report = run_delete(
        &FileSystemLocal::new(),
        std::slice::from_ref(&file),
        &cancel,
        |_| {},
    );

    assert!(report.cancelled && report.errors.is_empty());
    assert!(file.exists());
}
