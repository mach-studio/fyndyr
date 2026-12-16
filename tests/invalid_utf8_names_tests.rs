// Non-UTF-8 names are displayed with U+FFFD, while file operations use the real bytes.
#![cfg(target_os = "linux")]

use fyndyr::app::model::Fyndyr;
use fyndyr::file_systems::entry::{display_name, FileSystemEntry};
use fyndyr::file_systems::local::FileSystemLocal;
use fyndyr::file_systems::operations::FileSystem;
use fyndyr::message_handlers::entry::start_rename;
use fyndyr::services::file_ops::execute::{rename_item, transfer};
use fyndyr::services::file_ops::plan::{Transfer, TransferSource};
use fyndyr::services::rename_target::RenameTarget;
use fyndyr::services::search::local::search_local;
use fyndyr::services::search::query::{SearchMode, SearchQuery};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const RAW: &[u8] = b"caf\xe9 notes.txt";
const SHOWN: &str = "caf\u{FFFD} notes.txt";

fn invalid_file(dir: &Path) -> PathBuf {
    let path = dir.join(OsStr::from_bytes(RAW));
    fs::write(&path, "contents").unwrap();
    path
}

fn raw_names(dir: &Path) -> Vec<Vec<u8>> {
    let mut names: Vec<Vec<u8>> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().as_bytes().to_vec())
        .collect();
    names.sort();
    names
}

#[test]
fn an_invalid_name_is_shown_with_a_replacement_character_not_blank() {
    let dir = tempfile::tempdir().unwrap();
    let path = invalid_file(dir.path());

    let entries = FileSystemLocal::new().list_dir(dir.path()).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name(), SHOWN);

    assert_eq!(entries[0].path, path);
    assert_eq!(entries[0].path.file_name().unwrap().as_bytes(), RAW);

    assert_eq!(display_name(&path), SHOWN);
    assert_eq!(FileSystemEntry::new(path, None).name(), SHOWN);
    assert_eq!(display_name(Path::new("/")), "");
}

#[test]
fn search_finds_an_invalid_name_by_its_readable_part() {
    let dir = tempfile::tempdir().unwrap();
    let path = invalid_file(dir.path());
    let query = SearchQuery::new(dir.path().to_path_buf(), "notes", SearchMode::Name);

    let mut found = Vec::new();
    search_local(&query, &AtomicBool::new(false), |batch| {
        found.extend(batch);
        true
    });

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path, path);
    assert_eq!(found[0].name(), SHOWN);
}

#[test]
fn renaming_starts_with_the_shown_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = invalid_file(dir.path());
    let mut model = Fyndyr::default();

    let _ = start_rename(RenameTarget::Path(path), &mut model);

    assert_eq!(model.rename_state.unwrap().text, SHOWN);
}

#[test]
fn committing_the_shown_name_unchanged_keeps_the_real_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = invalid_file(dir.path());

    let renamed = rename_item(&FileSystemLocal::new(), &path, SHOWN).unwrap();

    assert_eq!(renamed, None);
    assert_eq!(raw_names(dir.path()), [RAW.to_vec()]);
}

#[test]
fn an_invalid_name_can_be_renamed_to_a_readable_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = invalid_file(dir.path());

    let renamed = rename_item(&FileSystemLocal::new(), &path, "cafe notes.txt").unwrap();

    assert_eq!(renamed, Some(dir.path().join("cafe notes.txt")));
    assert_eq!(raw_names(dir.path()), [b"cafe notes.txt".to_vec()]);
}

#[test]
fn copying_and_moving_keep_the_real_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = invalid_file(dir.path());
    let copies = dir.path().join("Copies");
    let moved = dir.path().join("Moved");
    fs::create_dir(&copies).unwrap();
    fs::create_dir(&moved).unwrap();
    let fs_local = FileSystemLocal::new();
    let source = || TransferSource {
        path: path.clone(),
        is_dir: false,
    };

    let copy = transfer(&fs_local, &[source()], Transfer::CopyInto(&copies));
    assert!(copy.errors.is_empty(), "{:?}", copy.errors);
    assert_eq!(raw_names(&copies), [RAW.to_vec()]);

    let duplicate = transfer(&fs_local, &[source()], Transfer::CopyInto(dir.path()));
    assert!(duplicate.errors.is_empty(), "{:?}", duplicate.errors);
    assert_eq!(
        duplicate.created[0].file_name().unwrap().as_bytes(),
        b"caf\xe9 notes copy.txt"
    );

    let mv = transfer(&fs_local, &[source()], Transfer::MoveInto(&moved));
    assert!(mv.errors.is_empty(), "{:?}", mv.errors);
    assert_eq!(raw_names(&moved), [RAW.to_vec()]);
    assert_eq!(
        fs::read_to_string(moved.join(OsStr::from_bytes(RAW))).unwrap(),
        "contents"
    );
    assert!(!path.exists());
}

#[test]
fn trashing_moves_the_real_file() {
    let root = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    let dir = root.path().join("files");
    fs::create_dir(&dir).unwrap();
    let path = invalid_file(&dir);

    FileSystemLocal::new()
        .trash(std::slice::from_ref(&path))
        .unwrap();

    assert!(raw_names(&dir).is_empty());
    let trashed = root.path().join("data/Trash/files");
    assert_eq!(raw_names(&trashed), [RAW.to_vec()]);
}
