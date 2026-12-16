// Symbolic links are listed as links and never followed by tree walks.
#![cfg(unix)]

use fyndyr::file_systems::entry::*;
use fyndyr::file_systems::kind::*;
use fyndyr::file_systems::local::*;
use fyndyr::file_systems::metadata::*;
use fyndyr::file_systems::operations::*;
use fyndyr::services::file_ops::execute::*;
use fyndyr::services::file_ops::plan::*;
use fyndyr::services::file_ops::progress::*;
use fyndyr::services::listing::*;
use fyndyr::services::operations::folder_stats::results::*;
use fyndyr::services::operations::folder_stats::scanner::*;
use fyndyr::services::sort::state::*;
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Returns "real/a.txt" (10 bytes) and "link" pointing to "real".
fn folder_with_link() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    fs::create_dir(&real).unwrap();
    fs::write(real.join("a.txt"), "0123456789").unwrap();
    let link = dir.path().join("link");
    symlink(&real, &link).unwrap();
    (dir, real, link)
}

fn listed(folder: &Path, name: &str) -> FileSystemEntry {
    FileSystemLocal::new()
        .list_dir(folder)
        .unwrap()
        .into_iter()
        .find(|entry| entry.name() == name)
        .unwrap()
}

fn link_size(link: &Path) -> u64 {
    fs::symlink_metadata(link).unwrap().len()
}

fn source(path: &Path) -> TransferSource {
    TransferSource {
        path: path.to_path_buf(),
        is_dir: false,
    }
}

fn scan(root: &Path) -> FolderStatsResults {
    let mut scanner =
        FolderStatsScanner::new(Arc::new(FileSystemLocal::new()), root.to_path_buf()).unwrap();
    while scanner.advance().unwrap().is_some() {}
    scanner.finish()
}

#[test]
fn test_a_link_to_a_folder_is_listed_as_a_link_that_opens_as_a_folder() {
    let (dir, _real, _link) = folder_with_link();

    let entry = listed(dir.path(), "link");

    assert!(entry.is_symlink());
    assert_eq!(entry.link_target(), Some(LinkTarget::Dir));
    assert!(entry.is_dir());
    assert!(!entry.is_real_dir());
    assert_eq!(entry.size(), link_size(&entry.path));
    assert!(listed(dir.path(), "real").is_real_dir());
}

#[test]
fn test_a_link_to_a_file_is_listed_as_a_file() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.txt"), "text").unwrap();
    symlink("a.txt", dir.path().join("to a.txt")).unwrap();

    let entry = listed(dir.path(), "to a.txt");

    assert_eq!(entry.link_target(), Some(LinkTarget::File));
    assert!(!entry.is_dir());
    assert!(!entry.is_broken_link());
}

#[test]
fn test_a_broken_link_is_listed_as_a_dimmed_file() {
    let dir = tempfile::tempdir().unwrap();
    symlink(dir.path().join("gone"), dir.path().join("broken.txt")).unwrap();

    let entries = FileSystemLocal::new().list_dir(dir.path()).unwrap();

    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    assert!(entry.is_broken_link());
    assert!(!entry.is_dir());
    assert_eq!(entry.kind(), Kind::File);
}

#[test]
fn test_folder_stats_count_a_link_once_without_going_into_it() {
    let (dir, _real, link) = folder_with_link();

    let stats = scan(dir.path());

    assert_eq!(stats.folders, 1);
    assert_eq!(stats.files, 2);
    assert_eq!(stats.total_size, 10 + link_size(&link));
}

#[test]
fn test_folder_stats_end_for_a_link_back_to_a_folder_above() {
    let dir = tempfile::tempdir().unwrap();
    let inner = dir.path().join("a/b");
    fs::create_dir_all(&inner).unwrap();
    let up = inner.join("up");
    symlink(dir.path(), &up).unwrap();

    let stats = scan(dir.path());

    assert_eq!((stats.folders, stats.files), (2, 1));
    assert_eq!(stats.total_size, link_size(&up));
}

#[test]
fn test_a_link_to_a_folder_is_not_expanded() {
    let (dir, real, link) = folder_with_link();
    let expanded: HashSet<PathBuf> = [real.clone(), link.clone()].into();

    let entries = list_tree(
        &FileSystemLocal::new(),
        dir.path(),
        &expanded,
        &SortState::default(),
    )
    .unwrap();

    let paths: Vec<&Path> = entries.iter().map(|e| e.path.as_path()).collect();
    assert_eq!(paths, [link.as_path(), real.as_path(), &real.join("a.txt")]);
}

#[test]
fn test_deleting_a_link_to_a_folder_leaves_the_folder() {
    let (_dir, real, link) = folder_with_link();

    let report = run_delete(
        &FileSystemLocal::new(),
        std::slice::from_ref(&link),
        &CancelFlag::new(),
        |_| {},
    );

    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(fs::symlink_metadata(&link).is_err());
    assert_eq!(
        fs::read_to_string(real.join("a.txt")).unwrap(),
        "0123456789"
    );
}

#[test]
fn test_deleting_a_folder_with_a_link_out_of_it_leaves_the_target() {
    let (dir, real, _link) = folder_with_link();
    let doomed = dir.path().join("doomed");
    fs::create_dir(&doomed).unwrap();
    symlink(&real, doomed.join("to real")).unwrap();

    remove_tree(&FileSystemLocal::new(), &doomed).unwrap();

    assert!(!doomed.exists());
    assert_eq!(
        fs::read_to_string(real.join("a.txt")).unwrap(),
        "0123456789"
    );
}

#[test]
fn test_copying_a_link_makes_a_link() {
    let (dir, real, link) = folder_with_link();
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();

    let report = transfer(
        &FileSystemLocal::new(),
        &[source(&link)],
        Transfer::CopyInto(&dest),
    );

    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let copy = dest.join("link");
    assert!(fs::symlink_metadata(&copy)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(fs::read_link(&copy).unwrap(), real);
}

#[test]
fn test_copying_a_folder_copies_the_links_in_it_as_links() {
    let (dir, real, _link) = folder_with_link();
    let outer = dir.path().join("outer");
    fs::create_dir(&outer).unwrap();
    symlink(&real, outer.join("to real")).unwrap();
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();

    let report = transfer(
        &FileSystemLocal::new(),
        &[TransferSource {
            path: outer,
            is_dir: true,
        }],
        Transfer::CopyInto(&dest),
    );

    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let copied = dest.join("outer/to real");
    assert_eq!(fs::read_link(&copied).unwrap(), real);
}

#[test]
fn test_moving_a_link_moves_the_link() {
    let (dir, real, link) = folder_with_link();
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();

    let report = transfer(
        &FileSystemLocal::new(),
        &[source(&link)],
        Transfer::MoveInto(&dest),
    );

    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(fs::symlink_metadata(&link).is_err());
    assert_eq!(fs::read_link(dest.join("link")).unwrap(), real);
    assert_eq!(
        fs::read_to_string(real.join("a.txt")).unwrap(),
        "0123456789"
    );
}

#[test]
fn test_copying_a_folder_with_a_link_back_up_ends() {
    let dir = tempfile::tempdir().unwrap();
    let outer = dir.path().join("outer");
    fs::create_dir_all(outer.join("inner")).unwrap();
    symlink(&outer, outer.join("inner/up")).unwrap();
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();

    let mut items_total = 0;
    let report = run_transfer(
        &FileSystemLocal::new(),
        &FileSystemLocal::new(),
        &[TransferSource {
            path: outer.clone(),
            is_dir: true,
        }],
        Transfer::CopyInto(&dest),
        &CancelFlag::new(),
        |progress| items_total = progress.items_total,
    );

    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(items_total, 3);
    assert_eq!(fs::read_link(dest.join("outer/inner/up")).unwrap(), outer);
}
