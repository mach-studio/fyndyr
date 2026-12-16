use fyndyr::file_systems::local::*;
use fyndyr::file_systems::operations::*;
use fyndyr::services::file_ops::execute::*;
use fyndyr::services::file_ops::plan::*;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::Barrier;
use std::thread;

#[test]
fn test_renaming_onto_a_file_fails_and_keeps_both() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a.txt"), dir.path().join("b.txt"));
    fs::write(&a, "a").unwrap();
    fs::write(&b, "b").unwrap();

    let error = FileSystemLocal::new().rename(&a, &b).unwrap_err();

    assert_eq!(error.kind, FsErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&a).unwrap(), "a");
    assert_eq!(fs::read_to_string(&b).unwrap(), "b");
}

#[test]
fn test_renaming_a_folder_onto_an_empty_folder_fails() {
    // std::fs::rename would replace the empty folder
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a"), dir.path().join("b"));
    fs::create_dir(&a).unwrap();
    fs::write(a.join("inside.txt"), "a").unwrap();
    fs::create_dir(&b).unwrap();

    let error = FileSystemLocal::new().rename(&a, &b).unwrap_err();

    assert_eq!(error.kind, FsErrorKind::AlreadyExists);
    assert!(a.join("inside.txt").exists());
    assert!(b.is_dir());
}

#[test]
fn test_renaming_to_a_free_name_works() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a.txt"), dir.path().join("b.txt"));
    fs::write(&a, "a").unwrap();

    FileSystemLocal::new().rename(&a, &b).unwrap();

    assert!(!a.exists());
    assert_eq!(fs::read_to_string(&b).unwrap(), "a");
}

#[test]
fn test_renaming_onto_a_broken_link_fails() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a.txt"), dir.path().join("b.txt"));
    fs::write(&a, "a").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("gone", &b).unwrap();
    #[cfg(not(unix))]
    fs::write(&b, "b").unwrap();

    let error = rename_no_replace(&a, &b).unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert!(a.exists());
}

#[test]
fn test_the_fallback_never_replaces_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, c) = (
        dir.path().join("a.txt"),
        dir.path().join("b.txt"),
        dir.path().join("c.txt"),
    );
    fs::write(&a, "a").unwrap();
    fs::write(&b, "b").unwrap();

    let error = rename_without_exclusive(&a, &b).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&b).unwrap(), "b");

    rename_without_exclusive(&a, &c).unwrap();
    assert!(!a.exists());
    assert_eq!(fs::read_to_string(&c).unwrap(), "a");
}

#[test]
fn test_the_fallback_refuses_to_move_a_folder_without_exclusive_rename() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, c) = (
        dir.path().join("a"),
        dir.path().join("b"),
        dir.path().join("c"),
    );
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();

    let error = rename_without_exclusive(&a, &b).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);

    let error = rename_without_exclusive(&a, &c).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Unsupported);
    assert!(a.is_dir() && b.is_dir());
    assert!(!c.exists());
}

#[test]
fn test_racing_renames_to_one_name_keep_both_files() {
    let dir = tempfile::tempdir().unwrap();
    for round in 0..200 {
        let (a, b) = (
            dir.path().join(format!("a{round}")),
            dir.path().join(format!("b{round}")),
        );
        let to = dir.path().join(format!("to{round}"));
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        let barrier = Barrier::new(2);

        let results: Vec<FsResult<()>> = thread::scope(|scope| {
            let racers = [&a, &b].map(|from| {
                let (barrier, to) = (&barrier, &to);
                scope.spawn(move || {
                    barrier.wait();
                    FileSystemLocal::new().rename(from, to)
                })
            });
            racers.map(|racer| racer.join().unwrap()).into()
        });

        assert_eq!(
            results.iter().filter(|r| r.is_ok()).count(),
            1,
            "round {round}"
        );
        let lost = results.iter().find_map(|r| r.as_ref().err()).unwrap();
        assert_eq!(lost.kind, FsErrorKind::AlreadyExists);
        let mut contents = vec![fs::read_to_string(&to).unwrap()];
        contents.extend(
            [&a, &b]
                .into_iter()
                .filter_map(|p| fs::read_to_string(p).ok()),
        );
        contents.sort();
        assert_eq!(contents, ["a", "b"], "round {round}");
    }
}

#[test]
fn test_renaming_onto_an_existing_hard_link_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("source");
    let to = dir.path().join("existing-link");
    fs::write(&from, b"source").unwrap();
    fs::hard_link(&from, &to).unwrap();

    let error = FileSystemLocal::new().rename(&from, &to).unwrap_err();

    assert_eq!(error.kind, FsErrorKind::AlreadyExists);
    assert_eq!(fs::read(&from).unwrap(), b"source");
    assert_eq!(fs::read(&to).unwrap(), b"source");
}

#[test]
fn test_racing_fallback_renames_keep_both_files() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b, to) = (
        dir.path().join("a"),
        dir.path().join("b"),
        dir.path().join("target"),
    );
    fs::write(&a, b"a").unwrap();
    fs::write(&b, b"b").unwrap();
    let barrier = Barrier::new(2);
    let results = thread::scope(|scope| {
        let racers = [&a, &b].map(|from| {
            let (barrier, to) = (&barrier, &to);
            scope.spawn(move || {
                barrier.wait();
                rename_without_exclusive(from, to)
            })
        });
        racers.map(|racer| racer.join().unwrap())
    });

    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    let error = results
        .iter()
        .find_map(|result| result.as_ref().err())
        .unwrap();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    let mut contents = vec![fs::read(&to).unwrap()];
    contents.extend([&a, &b].into_iter().filter_map(|path| fs::read(path).ok()));
    contents.sort();
    assert_eq!(contents, [b"a".to_vec(), b"b".to_vec()]);
}

#[cfg(unix)]
#[test]
fn test_fallback_moves_a_symlink_itself_and_keeps_broken_targets() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("link");
    let to = dir.path().join("renamed-link");
    std::os::unix::fs::symlink("missing", &from).unwrap();

    rename_without_exclusive(&from, &to).unwrap();
    assert!(fs::symlink_metadata(&from).is_err());
    assert_eq!(fs::read_link(&to).unwrap(), Path::new("missing"));

    let source = dir.path().join("source");
    fs::write(&source, b"source").unwrap();
    let error = rename_without_exclusive(&source, &to).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&source).unwrap(), b"source");
    assert_eq!(fs::read_link(&to).unwrap(), Path::new("missing"));
}

/// Returns a folder on another device than the temp folder, if any.
fn other_device(dir: &Path) -> Option<tempfile::TempDir> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let shm = Path::new("/dev/shm");
        let device = |path: &Path| fs::metadata(path).ok().map(|m| m.dev());
        if device(shm).is_some() && device(shm) != device(dir) {
            return tempfile::tempdir_in(shm).ok();
        }
    }
    let _ = dir;
    None
}

#[test]
fn test_moving_to_another_device_copies_and_retains_sources() {
    let dir = tempfile::tempdir().unwrap();
    let Some(other) = other_device(dir.path()) else {
        eprintln!("No second device here: skipped");
        return;
    };
    let file = dir.path().join("a.txt");
    fs::write(&file, "a").unwrap();
    let folder = dir.path().join("Folder");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("inner.txt"), "inner").unwrap();

    let error = FileSystemLocal::new()
        .rename(&file, &other.path().join("a.txt"))
        .unwrap_err();
    assert_eq!(error.kind, FsErrorKind::CrossDevice);

    let report = transfer(
        &FileSystemLocal::new(),
        &[
            TransferSource {
                path: file.clone(),
                is_dir: false,
            },
            TransferSource {
                path: folder.clone(),
                is_dir: true,
            },
        ],
        Transfer::MoveInto(other.path()),
    );

    assert_eq!(report.errors.len(), 2, "{report:?}");
    assert!(report
        .errors
        .iter()
        .all(|e| e.kind == FsErrorKind::SourceRetained));
    assert_eq!(report.created.len(), 2);
    assert!(file.exists() && folder.exists());
    assert_eq!(fs::read_to_string(other.path().join("a.txt")).unwrap(), "a");
    let moved = other.path().join("Folder/inner.txt");
    assert_eq!(fs::read_to_string(moved).unwrap(), "inner");
}

#[test]
fn test_moving_to_another_device_never_replaces() {
    let dir = tempfile::tempdir().unwrap();
    let Some(other) = other_device(dir.path()) else {
        eprintln!("No second device here: skipped");
        return;
    };
    let file = dir.path().join("a.txt");
    fs::write(&file, "new").unwrap();
    let taken = other.path().join("a.txt");
    fs::write(&taken, "old").unwrap();

    // Neither a direct rename nor a copy fallback replaces it
    let renamed = FileSystemLocal::new().rename(&file, &taken).unwrap_err();
    let copied = FileSystemLocal::new()
        .create_writer(&taken, DEFAULT_FILE_MODE)
        .err()
        .unwrap();

    assert_eq!(renamed.kind, FsErrorKind::CrossDevice);
    assert_eq!(copied.kind, FsErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&taken).unwrap(), "old");
    assert_eq!(fs::read_to_string(&file).unwrap(), "new");
}
