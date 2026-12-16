//! Cross-device moves copy conservatively: no path-based source deletion,
//! even when another application saves or a directory gains new children.
mod common;

use common::FaultyFs;
use fyndyr::file_systems::local::FileSystemLocal;
use fyndyr::file_systems::operations::FsErrorKind;
use fyndyr::services::file_ops::execute::{run_transfer, TransferReport};
use fyndyr::services::file_ops::plan::{Transfer, TransferSource};
use fyndyr::services::file_ops::progress::{CancelFlag, JobProgress};
use std::fs;
use std::path::Path;

fn moving_fs() -> FaultyFs<FileSystemLocal> {
    FaultyFs {
        cross_device_rename: true,
        ..FaultyFs::local()
    }
}

fn move_with(
    source: &Path,
    destination: &Path,
    cancel: &CancelFlag,
    progress: impl FnMut(&JobProgress),
) -> TransferReport {
    let filesystem = moving_fs();
    run_transfer(
        &filesystem,
        &filesystem,
        &[TransferSource {
            path: source.to_path_buf(),
            is_dir: source.is_dir(),
        }],
        Transfer::MoveInto(destination),
        cancel,
        progress,
    )
}

fn assert_retained(report: &TransferReport, source: &Path, destination: &Path) {
    assert!(!report.cancelled, "{report:?}");
    assert_eq!(report.errors.len(), 1, "{report:?}");
    assert_eq!(report.errors[0].kind, FsErrorKind::SourceRetained);
    assert_eq!(report.errors[0].path.as_path(), source);
    assert_eq!(report.created, [destination.to_path_buf()]);
    assert!(report.errors[0]
        .message
        .contains(&source.display().to_string()));
    assert!(report.errors[0]
        .message
        .contains(&destination.display().to_string()));
}

#[test]
fn atomic_save_after_copying_keeps_the_new_source_version() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("notes");
    let destination = root.path().join("destination");
    let saved = root.path().join("saved-version");
    fs::write(&source, b"copied version").unwrap();
    fs::write(&saved, b"new version").unwrap();
    fs::create_dir(&destination).unwrap();
    let mut changed = false;

    let report = move_with(&source, &destination, &CancelFlag::new(), |p| {
        if !changed && p.items_done > 0 {
            fs::rename(&saved, &source).unwrap();
            changed = true;
        }
    });

    assert!(changed);
    assert_retained(&report, &source, &destination.join("notes"));
    assert_eq!(fs::read(&source).unwrap(), b"new version");
    assert_eq!(
        fs::read(destination.join("notes")).unwrap(),
        b"copied version"
    );
}

#[test]
fn in_place_save_after_copying_keeps_the_new_source_contents() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("notes");
    let destination = root.path().join("destination");
    fs::write(&source, b"copied version").unwrap();
    fs::create_dir(&destination).unwrap();
    let mut changed = false;

    let report = move_with(&source, &destination, &CancelFlag::new(), |p| {
        if !changed && p.items_done > 0 {
            fs::write(&source, b"new version").unwrap();
            changed = true;
        }
    });

    assert!(changed);
    assert_retained(&report, &source, &destination.join("notes"));
    assert_eq!(fs::read(&source).unwrap(), b"new version");
    assert_eq!(
        fs::read(destination.join("notes")).unwrap(),
        b"copied version"
    );
}

#[test]
fn a_child_added_after_the_directory_listing_is_not_deleted() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("folder");
    let destination = root.path().join("destination");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&destination).unwrap();
    fs::write(source.join("listed"), b"copied").unwrap();
    let mut changed = false;

    let report = move_with(&source, &destination, &CancelFlag::new(), |p| {
        if !changed && p.items_done == 1 {
            // Source children were listed before the destination root was created
            fs::write(source.join("new-child"), b"keep me").unwrap();
            changed = true;
        }
    });

    assert!(changed);
    assert_retained(&report, &source, &destination.join("folder"));
    assert_eq!(fs::read(source.join("new-child")).unwrap(), b"keep me");
    assert_eq!(fs::read(source.join("listed")).unwrap(), b"copied");
    assert_eq!(
        fs::read(destination.join("folder/listed")).unwrap(),
        b"copied"
    );
    assert!(!destination.join("folder/new-child").exists());
}

#[test]
fn a_nested_directory_replacement_survives() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("folder");
    let destination = root.path().join("destination");
    let previous = root.path().join("previous-subfolder");
    fs::create_dir_all(source.join("sub")).unwrap();
    fs::create_dir(&destination).unwrap();
    fs::write(source.join("sub/listed"), b"copied").unwrap();
    let mut changed = false;

    let report = move_with(&source, &destination, &CancelFlag::new(), |p| {
        if !changed && p.items_done >= 3 {
            fs::rename(source.join("sub"), &previous).unwrap();
            fs::create_dir(source.join("sub")).unwrap();
            fs::write(source.join("sub/new-child"), b"keep me").unwrap();
            // Keeps a corresponding path for metadata reads on macOS
            fs::write(source.join("sub/listed"), b"new version").unwrap();
            changed = true;
        }
    });

    assert!(changed);
    assert_retained(&report, &source, &destination.join("folder"));
    assert_eq!(fs::read(source.join("sub/new-child")).unwrap(), b"keep me");
    assert_eq!(fs::read(source.join("sub/listed")).unwrap(), b"new version");
    assert_eq!(fs::read(previous.join("listed")).unwrap(), b"copied");
}

#[test]
fn cancelling_a_cross_device_copy_keeps_the_source() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("large-file");
    let destination = root.path().join("destination");
    let contents = vec![42u8; 1024 * 1024];
    fs::write(&source, &contents).unwrap();
    fs::create_dir(&destination).unwrap();
    let cancel = CancelFlag::new();

    let report = move_with(&source, &destination, &cancel, |p| {
        if p.bytes_done > 0 {
            cancel.cancel();
        }
    });

    assert!(report.cancelled);
    assert!(report.errors.is_empty(), "{report:?}");
    assert!(report.created.is_empty());
    assert_eq!(fs::read(&source).unwrap(), contents);
    assert!(!destination.join("large-file").exists());
}

#[test]
fn same_filesystem_moves_still_complete_normally() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("notes");
    let destination = root.path().join("destination");
    fs::write(&source, b"contents").unwrap();
    fs::create_dir(&destination).unwrap();
    let filesystem = FileSystemLocal::new();

    let report = run_transfer(
        &filesystem,
        &filesystem,
        &[TransferSource {
            path: source.clone(),
            is_dir: false,
        }],
        Transfer::MoveInto(&destination),
        &CancelFlag::new(),
        |_| {},
    );

    assert!(report.errors.is_empty(), "{report:?}");
    assert_eq!(report.created, [destination.join("notes")]);
    assert!(!source.exists());
    assert_eq!(fs::read(destination.join("notes")).unwrap(), b"contents");
}
