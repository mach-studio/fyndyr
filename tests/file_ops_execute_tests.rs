mod common;

use common::FaultyFs;
use fyndyr::file_systems::local::*;
use fyndyr::file_systems::operations::*;
use fyndyr::services::file_ops::execute::*;
use fyndyr::services::file_ops::plan::*;
use std::fs;
use std::path::{Path, PathBuf};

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

#[test]
fn test_paste_onto_a_taken_name_makes_a_copy() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("x.txt");
    fs::write(&file, "original").unwrap();

    let fs_local = FileSystemLocal::new();
    let first = transfer(&fs_local, &[source(&file)], Transfer::CopyInto(dir.path()));
    let second = transfer(&fs_local, &[source(&file)], Transfer::CopyInto(dir.path()));

    assert!(first.errors.is_empty() && second.errors.is_empty());
    assert_eq!(first.created, [dir.path().join("x copy.txt")]);
    assert_eq!(second.created, [dir.path().join("x copy 2.txt")]);
    assert_eq!(names(dir.path()), ["x copy 2.txt", "x copy.txt", "x.txt"]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "original");
}

#[test]
fn test_copy_folder_tree() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("Projects");
    fs::create_dir_all(src.join("a/b")).unwrap();
    fs::create_dir(src.join("empty")).unwrap();
    fs::write(src.join("a/b/deep.txt"), "deep").unwrap();
    let dest = dir.path().join("Backup");
    fs::create_dir(&dest).unwrap();

    let report = transfer(
        &FileSystemLocal::new(),
        &[source(&src)],
        Transfer::CopyInto(&dest),
    );

    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(
        fs::read_to_string(dest.join("Projects/a/b/deep.txt")).unwrap(),
        "deep"
    );
    assert!(dest.join("Projects/empty").is_dir());
}

#[test]
fn test_folder_into_itself_is_refused_and_nothing_is_created() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("Projects");
    fs::create_dir_all(src.join("sub")).unwrap();

    for into in [src.clone(), src.join("sub")] {
        let report = transfer(
            &FileSystemLocal::new(),
            &[source(&src)],
            Transfer::CopyInto(&into),
        );
        assert!(report.created.is_empty());
        assert_eq!(report.errors[0].kind, FsErrorKind::IntoItself);
    }
    assert_eq!(names(&src), ["sub"]);
    assert!(names(&src.join("sub")).is_empty());
}

#[test]
fn test_drop_onto_a_folder_with_the_same_name_inside_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("Target");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("report.txt"), "already there").unwrap();
    fs::create_dir(target.join("Photos")).unwrap();
    fs::write(target.join("Photos/old.jpg"), "old").unwrap();

    let file = dir.path().join("report.txt");
    fs::write(&file, "new").unwrap();
    let folder = dir.path().join("Photos");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("new.jpg"), "new").unwrap();

    let report = transfer(
        &FileSystemLocal::new(),
        &[source(&file), source(&folder)],
        Transfer::CopyInto(&target),
    );

    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(
        fs::read_to_string(target.join("report.txt")).unwrap(),
        "already there"
    );
    assert_eq!(
        fs::read_to_string(target.join("report copy.txt")).unwrap(),
        "new"
    );
    assert_eq!(names(&target.join("Photos")), ["old.jpg"]);
    assert_eq!(names(&target.join("Photos copy")), ["new.jpg"]);
}

#[test]
fn test_duplicate_lands_next_to_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let nested = dir.path().join("a/b");
    fs::create_dir_all(&nested).unwrap();
    let file = nested.join("notes.txt");
    fs::write(&file, "n").unwrap();

    let report = transfer(
        &FileSystemLocal::new(),
        &[source(&file)],
        Transfer::Duplicate,
    );

    assert_eq!(report.created, [nested.join("notes copy.txt")]);
    assert_eq!(names(&nested), ["notes copy.txt", "notes.txt"]);
    assert_eq!(names(dir.path()), ["a"]);
}

#[cfg(unix)]
#[test]
fn test_symlinks_are_copied_as_links_not_followed() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("Folder");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("file.txt"), "f").unwrap();
    symlink("file.txt", src.join("to-file")).unwrap();
    // A link back up the tree would loop forever if followed
    symlink("..", src.join("loop")).unwrap();
    symlink("nowhere", src.join("broken")).unwrap();

    let report = transfer(
        &FileSystemLocal::new(),
        &[source(&src)],
        Transfer::Duplicate,
    );

    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let copy = dir.path().join("Folder copy");
    for link in ["to-file", "loop", "broken"] {
        assert!(fs::symlink_metadata(copy.join(link))
            .unwrap()
            .file_type()
            .is_symlink());
    }
    assert_eq!(
        fs::read_link(copy.join("loop")).unwrap(),
        PathBuf::from("..")
    );
    assert_eq!(names(&copy), ["broken", "file.txt", "loop", "to-file"]);
}

#[test]
fn test_one_failure_does_not_stop_the_others() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a.txt", "bad.txt", "c.txt"] {
        fs::write(dir.path().join(name), name).unwrap();
    }
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();
    let faulty = FaultyFs {
        fail_copies: vec!["bad.txt"],
        ..FaultyFs::local()
    };
    let sources: Vec<_> = ["a.txt", "bad.txt", "c.txt"]
        .iter()
        .map(|n| source(&dir.path().join(n)))
        .collect();

    let report = transfer(&faulty, &sources, Transfer::CopyInto(&dest));

    assert_eq!(report.created, [dest.join("a.txt"), dest.join("c.txt")]);
    assert_eq!(report.errors.len(), 1);
    assert_eq!(report.errors[0].kind, FsErrorKind::PermissionDenied);
}

#[test]
fn test_move_across_devices_copies_and_retains_the_source() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("Folder");
    fs::create_dir_all(src.join("sub")).unwrap();
    fs::write(src.join("sub/f.txt"), "f").unwrap();
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();
    let faulty = FaultyFs {
        cross_device_rename: true,
        ..FaultyFs::local()
    };

    let report = transfer(&faulty, &[source(&src)], Transfer::MoveInto(&dest));

    assert_eq!(report.errors.len(), 1, "{report:?}");
    assert_eq!(report.errors[0].kind, FsErrorKind::SourceRetained);
    assert_eq!(report.created, [dest.join("Folder")]);
    assert!(src.exists());
    assert_eq!(
        fs::read_to_string(dest.join("Folder/sub/f.txt")).unwrap(),
        "f"
    );
}

#[test]
fn test_rename_refuses_a_taken_name() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a.txt"), dir.path().join("b.txt"));
    fs::write(&a, "a").unwrap();
    fs::write(&b, "keep me").unwrap();

    let error = rename_item(&FileSystemLocal::new(), &a, "b.txt").unwrap_err();

    assert_eq!(error.kind, FsErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&a).unwrap(), "a");
    assert_eq!(fs::read_to_string(&b).unwrap(), "keep me");
}

#[test]
fn test_rename_validates_and_renames() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.txt");
    fs::write(&a, "a").unwrap();
    let local = FileSystemLocal::new();

    for bad in ["", "  ", ".", "..", "sub/b.txt"] {
        let error = rename_item(&local, &a, bad).unwrap_err();
        assert_eq!(error.kind, FsErrorKind::InvalidName, "{bad:?}");
    }
    assert_eq!(rename_item(&local, &a, "a.txt").unwrap(), None);
    assert_eq!(
        rename_item(&local, &a, "b.txt").unwrap(),
        Some(dir.path().join("b.txt"))
    );
    assert_eq!(names(dir.path()), ["b.txt"]);
}

#[test]
fn test_rename_changing_only_case() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("notes.txt");
    fs::write(&a, "n").unwrap();
    // On a case-insensitive volume the target is the same file; renaming must still be allowed
    rename_item(&FileSystemLocal::new(), &a, "Notes.txt").unwrap();
    assert_eq!(names(dir.path()), ["Notes.txt"]);
}

#[test]
fn test_create_untitled_counts_up() {
    let dir = tempfile::tempdir().unwrap();
    let local = FileSystemLocal::new();
    let first = create_untitled(&local, dir.path(), "Untitled folder", true).unwrap();
    let second = create_untitled(&local, dir.path(), "Untitled folder", true).unwrap();
    let file = create_untitled(&local, dir.path(), "Untitled file", false).unwrap();
    assert_eq!(first, dir.path().join("Untitled folder"));
    assert_eq!(second, dir.path().join("Untitled folder 2"));
    assert!(first.is_dir() && second.is_dir());
    assert!(file.is_file());
}

#[test]
fn test_trash_is_unsupported_unless_implemented() {
    // Remote hosts refuse rather than touching local files
    let faulty = FaultyFs::remote();
    let error = faulty.trash(&[PathBuf::from("/tmp/anything")]).unwrap_err();
    assert_eq!(error.kind, FsErrorKind::Unsupported);
}
