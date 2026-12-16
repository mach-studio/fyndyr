mod common;

use common::FaultyFs;
use fyndyr::file_systems::entry::*;
use fyndyr::file_systems::local::*;
use fyndyr::file_systems::operations::*;
use fyndyr::file_systems::tagged_entries::*;
use fyndyr::services::file_ops::execute::*;
use fyndyr::services::file_ops::plan::*;
use fyndyr::services::file_ops::progress::*;
use fyndyr::services::operations::file_job::operation::*;
use fyndyr::services::operations::operation::*;
use iced::task::Sipper;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const KIB: usize = 1024;

fn source(path: &Path) -> TransferSource {
    TransferSource {
        path: path.to_path_buf(),
        is_dir: path.is_dir(),
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn sized(path: &Path, bytes: usize) {
    fs::write(path, vec![b'x'; bytes]).unwrap();
}

fn entries(paths: &[PathBuf]) -> Vec<FileSystemEntry> {
    paths
        .iter()
        .map(|path| FileSystemEntry::from_local(path.clone(), fs::metadata(path).unwrap()))
        .collect()
}

#[test]
fn test_progress_counts_up_to_the_totals() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("folder");
    fs::create_dir(&folder).unwrap();
    sized(&dir.path().join("a.bin"), 300 * KIB);
    sized(&folder.join("b.bin"), 600 * KIB);
    sized(&folder.join("c.bin"), KIB);
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();

    let mut seen: Vec<JobProgress> = Vec::new();
    let local = FileSystemLocal::new();
    let report = run_transfer(
        &local,
        &local,
        &[source(&dir.path().join("a.bin")), source(&folder)],
        Transfer::CopyInto(&dest),
        &CancelFlag::new(),
        |progress| seen.push(progress.clone()),
    );

    assert!(report.errors.is_empty() && !report.cancelled, "{report:?}");
    assert!(seen.first().unwrap().preparing);
    let last = seen.last().unwrap();
    assert!(!last.preparing);
    assert_eq!(last.bytes_total, (901 * KIB) as u64);
    assert_eq!(last.bytes_done, last.bytes_total);

    assert_eq!((last.items_done, last.items_total), (4, 4));
    assert_eq!(last.fraction(), 1.0);

    let copying: Vec<_> = seen.iter().filter(|p| !p.preparing).collect();
    assert!(copying
        .windows(2)
        .all(|w| w[0].bytes_done <= w[1].bytes_done));

    assert!(copying.len() > 4);
}

#[test]
fn test_cancel_mid_file_removes_the_partial_copy() {
    let dir = tempfile::tempdir().unwrap();
    let big = dir.path().join("big.bin");
    sized(&big, 2048 * KIB);
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();
    sized(&dest.join("big.bin"), 10);

    let cancel = CancelFlag::new();
    let local = FileSystemLocal::new();
    let report = run_transfer(
        &local,
        &local,
        &[source(&big)],
        Transfer::CopyInto(&dest),
        &cancel,
        |progress| {
            if progress.bytes_done >= (512 * KIB) as u64 {
                cancel.cancel();
            }
        },
    );

    assert!(report.cancelled);
    assert!(report.created.is_empty() && report.errors.is_empty());
    // The partial "big copy.bin" is removed; the existing item is untouched
    assert_eq!(names(&dest), ["big.bin"]);
    assert_eq!(fs::metadata(dest.join("big.bin")).unwrap().len(), 10);
    assert_eq!(fs::metadata(&big).unwrap().len(), (2048 * KIB) as u64);
}

#[test]
fn test_cancel_keeps_finished_items_and_removes_the_partial_folder() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("a.txt");
    fs::write(&first, "done before cancelling").unwrap();
    let folder = dir.path().join("b folder");
    fs::create_dir(&folder).unwrap();
    for name in ["1.bin", "2.bin", "3.bin"] {
        sized(&folder.join(name), 512 * KIB);
    }
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();

    let cancel = CancelFlag::new();
    let local = FileSystemLocal::new();
    let report = run_transfer(
        &local,
        &local,
        &[source(&first), source(&folder)],
        Transfer::CopyInto(&dest),
        &cancel,
        |progress| {
            if progress.current.as_deref() == Some(&*folder.join("2.bin")) {
                cancel.cancel();
            }
        },
    );

    assert!(report.cancelled);
    assert_eq!(report.created, [dest.join("a.txt")]);
    assert_eq!(names(&dest), ["a.txt"]);
}

#[test]
fn test_cancel_before_starting_copies_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    fs::write(&file, "a").unwrap();
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();
    let cancel = CancelFlag::new();
    cancel.cancel();

    let local = FileSystemLocal::new();
    let report = run_transfer(
        &local,
        &local,
        &[source(&file)],
        Transfer::CopyInto(&dest),
        &cancel,
        |_| {},
    );

    assert!(report.cancelled);
    assert!(names(&dest).is_empty());
}

#[test]
fn test_failed_file_is_removed_and_the_rest_carry_on() {
    let dir = tempfile::tempdir().unwrap();
    sized(&dir.path().join("a.bin"), 1024 * KIB);
    fs::write(dir.path().join("b.txt"), "small").unwrap();
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();

    let faulty = FaultyFs {
        fail_after_bytes: Some((300 * KIB) as u64),
        ..FaultyFs::local()
    };

    let report = run_transfer(
        &faulty,
        &faulty,
        &[
            source(&dir.path().join("a.bin")),
            source(&dir.path().join("b.txt")),
        ],
        Transfer::CopyInto(&dest),
        &CancelFlag::new(),
        |_| {},
    );

    assert_eq!(report.errors.len(), 1);
    assert_eq!(report.errors[0].path, dest.join("a.bin"));
    assert_eq!(report.created, [dest.join("b.txt")]);
    assert_eq!(names(&dest), ["b.txt"]);
}

#[test]
fn test_failure_inside_a_folder_removes_that_folder_copy_only() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Photos");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("ok.jpg"), "ok").unwrap();
    fs::write(folder.join("locked.jpg"), "no").unwrap();
    let dest = dir.path().join("dest");
    fs::create_dir_all(dest.join("Photos")).unwrap();
    fs::write(dest.join("Photos/old.jpg"), "old").unwrap();
    let faulty = FaultyFs {
        fail_copies: vec!["locked.jpg"],
        ..FaultyFs::local()
    };

    let report = run_transfer(
        &faulty,
        &faulty,
        &[source(&folder)],
        Transfer::CopyInto(&dest),
        &CancelFlag::new(),
        |_| {},
    );

    assert_eq!(report.errors.len(), 1);
    assert_eq!(report.errors[0].kind, FsErrorKind::PermissionDenied);
    // The partial "Photos copy" is removed; the existing "Photos" is untouched
    assert_eq!(names(&dest), ["Photos"]);
    assert_eq!(names(&dest.join("Photos")), ["old.jpg"]);
}

#[test]
fn test_delete_reports_progress_and_stops_when_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let paths: Vec<PathBuf> = ["a", "b", "c"]
        .iter()
        .map(|name| {
            let folder = dir.path().join(name);
            fs::create_dir(&folder).unwrap();
            fs::write(folder.join("f.txt"), "f").unwrap();
            folder
        })
        .collect();

    let cancel = CancelFlag::new();
    let mut last = JobProgress::default();
    let report = run_delete(&FileSystemLocal::new(), &paths, &cancel, |progress| {
        last = progress.clone();

        if progress.items_done == 2 {
            cancel.cancel();
        }
    });

    assert!(report.cancelled && report.errors.is_empty());
    assert_eq!(last.items_total, 6);
    assert_eq!(last.bytes_total, 0, "deleting is counted by items");
    assert_eq!(names(dir.path()), ["b", "c"]);
}

#[test]
fn test_delete_removes_trees_without_following_links() {
    let dir = tempfile::tempdir().unwrap();
    let keep = dir.path().join("keep");
    fs::create_dir(&keep).unwrap();
    fs::write(keep.join("precious.txt"), "p").unwrap();
    let doomed = dir.path().join("doomed");
    fs::create_dir_all(doomed.join("sub")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&keep, doomed.join("link-to-keep")).unwrap();

    let report = run_delete(
        &FileSystemLocal::new(),
        std::slice::from_ref(&doomed),
        &CancelFlag::new(),
        |_| {},
    );

    assert!(report.errors.is_empty(), "{report:?}");
    assert!(!doomed.exists());
    assert_eq!(names(&keep), ["precious.txt"]);
}

#[test]
fn test_copy_from_another_file_system() {
    let remote_dir = tempfile::tempdir().unwrap();
    let local_dir = tempfile::tempdir().unwrap();
    let folder = remote_dir.path().join("Photos");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("pic.jpg"), "pic").unwrap();
    fs::write(
        local_dir.path().join("Photos"),
        "a file already named Photos",
    )
    .unwrap();

    let remote: Arc<dyn FileSystem> = Arc::new(FaultyFs::remote());
    let local: Arc<dyn FileSystem> = Arc::new(FileSystemLocal::new());
    let clipboard = TaggedEntries::new(remote, entries(&[folder]));
    assert!(!clipboard.is_on(local.as_ref()));

    let job = clipboard.copy_into(local, local_dir.path().to_path_buf());
    let report = job.run(&CancelFlag::new(), |_| {});

    assert!(report.errors.is_empty(), "{report:?}");
    assert_eq!(report.created, [local_dir.path().join("Photos copy")]);
    assert_eq!(
        fs::read_to_string(local_dir.path().join("Photos copy/pic.jpg")).unwrap(),
        "pic"
    );
}

#[test]
fn test_duplicate_job_stays_on_the_items_file_system() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.txt");
    fs::write(&file, "n").unwrap();
    let items = TaggedEntries::new(Arc::new(FileSystemLocal::new()), entries(&[file]));

    let report = items.duplicate().run(&CancelFlag::new(), |_| {});

    assert_eq!(report.created, [dir.path().join("notes copy.txt")]);
}

#[test]
fn test_operation_runs_on_its_own_thread_and_streams_progress() {
    let dir = tempfile::tempdir().unwrap();
    let big = dir.path().join("big.bin");
    sized(&big, 4096 * KIB);
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();
    let local: Arc<dyn FileSystem> = Arc::new(FileSystemLocal::new());
    let items = TaggedEntries::new(local.clone(), entries(&[big]));

    let operation = FileJobOperation {
        job: items.copy_into(local, dest.clone()),
        cancel: CancelFlag::new(),
    };
    let mut sipper = operation.into_sipper().pin();
    let mut updates = 0;
    while let Some(progress) = futures::executor::block_on(sipper.sip()) {
        assert!(progress.bytes_done <= progress.bytes_total || progress.preparing);
        updates += 1;
    }
    let report = futures::executor::block_on(sipper);

    assert!(updates >= 1);
    assert_eq!(report.created, [dest.join("big.bin")]);
    assert_eq!(
        fs::metadata(dest.join("big.bin")).unwrap().len(),
        (4096 * KIB) as u64
    );
}

#[test]
fn test_cancelling_the_operation_from_outside() {
    let dir = tempfile::tempdir().unwrap();
    let big = dir.path().join("big.bin");
    sized(&big, 8192 * KIB);
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();
    let local: Arc<dyn FileSystem> = Arc::new(FileSystemLocal::new());
    let items = TaggedEntries::new(local.clone(), entries(&[big]));

    let cancel = CancelFlag::new();
    cancel.cancel();
    let operation = FileJobOperation {
        job: items.copy_into(local, dest.clone()),
        cancel,
    };
    let mut sipper = operation.into_sipper().pin();
    while futures::executor::block_on(sipper.sip()).is_some() {}
    let report = futures::executor::block_on(sipper);

    assert!(report.cancelled);
    assert!(names(&dest).is_empty());
}
