mod common;

use common::FaultyFs;
use flate2::read::DeflateDecoder;
use fyndyr::app::model::*;
use fyndyr::file_systems::entry::*;
use fyndyr::file_systems::local::*;
use fyndyr::file_systems::tagged_entries::*;
use fyndyr::message_handlers::entry::*;
use fyndyr::message_handlers::jobs::*;
use fyndyr::services::file_ops::compress::*;
use fyndyr::services::file_ops::execute::*;
use fyndyr::services::file_ops::progress::*;
use fyndyr::ui::jobs::state::*;
use fyndyr::ui::path::context_menu::*;
use std::collections::{BTreeMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Read;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Once};

#[derive(Debug)]
struct ZipEntry {
    /// Unix file type and permission bits.
    mode: u32,
    data: Vec<u8>,
}

fn u16_at(bytes: &[u8], at: usize) -> usize {
    u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

/// Returns every entry by name, checking each checksum and the local headers.
fn read_zip(path: &Path) -> BTreeMap<String, ZipEntry> {
    let bytes = fs::read(path).unwrap();
    let end = (0..=bytes.len() - 22)
        .rev()
        .find(|&at| u32_at(&bytes, at) == 0x0605_4b50)
        .expect("end of central directory");
    let count = u16_at(&bytes, end + 10);
    let mut at = u32_at(&bytes, end + 16) as usize;
    let mut entries = BTreeMap::new();
    for _ in 0..count {
        assert_eq!(u32_at(&bytes, at), 0x0201_4b50, "central header");
        let method = u16_at(&bytes, at + 10);
        let crc = u32_at(&bytes, at + 16);
        let compressed = u32_at(&bytes, at + 20) as usize;
        let size = u32_at(&bytes, at + 24) as usize;
        let name_len = u16_at(&bytes, at + 28);
        let extra_len = u16_at(&bytes, at + 30);
        let comment_len = u16_at(&bytes, at + 32);
        let external = u32_at(&bytes, at + 38);
        let offset = u32_at(&bytes, at + 42) as usize;
        let name = String::from_utf8(bytes[at + 46..at + 46 + name_len].to_vec()).unwrap();
        at += 46 + name_len + extra_len + comment_len;

        assert_eq!(u32_at(&bytes, offset), 0x0403_4b50, "local header");
        let local_name_len = u16_at(&bytes, offset + 26);
        let local_extra_len = u16_at(&bytes, offset + 28);
        assert_eq!(
            &bytes[offset + 30..offset + 30 + local_name_len],
            name.as_bytes()
        );
        let start = offset + 30 + local_name_len + local_extra_len;
        let raw = &bytes[start..start + compressed];
        let data = match method {
            0 => raw.to_vec(),
            8 => {
                let mut data = Vec::new();
                DeflateDecoder::new(raw).read_to_end(&mut data).unwrap();
                data
            }
            other => panic!("method {other}"),
        };
        assert_eq!(data.len(), size, "{name}");
        let mut check = flate2::Crc::new();
        check.update(&data);
        assert_eq!(check.sum(), crc, "{name}");
        entries.insert(
            name,
            ZipEntry {
                mode: external >> 16,
                data,
            },
        );
    }
    entries
}

fn names(entries: &BTreeMap<String, ZipEntry>) -> Vec<&str> {
    entries.keys().map(String::as_str).collect()
}

fn listing(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn compress(sources: &[PathBuf], folder: &Path) -> TransferReport {
    run_compress(
        &FileSystemLocal::new(),
        sources,
        folder,
        &CancelFlag::new(),
        |_| {},
    )
}

fn free(_: &OsStr) -> bool {
    false
}

#[test]
fn test_one_item_is_named_after_it_with_its_whole_name() {
    assert_eq!(
        archive_name(&[PathBuf::from("/a/foo")], free),
        Some(OsString::from("foo.zip"))
    );

    assert_eq!(
        archive_name(&[PathBuf::from("/a/report.pdf")], free),
        Some(OsString::from("report.pdf.zip"))
    );
}

#[test]
fn test_several_items_make_archive_zip() {
    let sources = [PathBuf::from("/a/x"), PathBuf::from("/a/y")];
    assert_eq!(
        archive_name(&sources, free),
        Some(OsString::from("Archive.zip"))
    );
}

#[test]
fn test_taken_names_count_up() {
    let taken: HashSet<OsString> = ["foo.zip", "foo 2.zip", "Archive.zip"]
        .into_iter()
        .map(OsString::from)
        .collect();
    assert_eq!(
        archive_name(&[PathBuf::from("/a/foo")], |n| taken.contains(n)),
        Some(OsString::from("foo 3.zip"))
    );
    let sources = [PathBuf::from("/a/x"), PathBuf::from("/a/y")];
    assert_eq!(
        archive_name(&sources, |n| taken.contains(n)),
        Some(OsString::from("Archive 2.zip"))
    );
}

#[test]
fn test_archive_goes_next_to_items_in_one_folder() {
    let fallback = Path::new("/shown");
    assert_eq!(
        archive_folder(&[PathBuf::from("/a/x"), PathBuf::from("/a/y")], fallback),
        PathBuf::from("/a")
    );

    assert_eq!(
        archive_folder(&[PathBuf::from("/a/x"), PathBuf::from("/b/y")], fallback),
        PathBuf::from("/shown")
    );
}

#[test]
fn test_items_inside_chosen_folders_are_left_out() {
    let sources = [
        PathBuf::from("/a/folder/inner.txt"),
        PathBuf::from("/a/folder"),
        PathBuf::from("/a/folder2"),
        PathBuf::from("/a/folder"),
    ];
    assert_eq!(
        top_level_sources(&sources),
        [PathBuf::from("/a/folder"), PathBuf::from("/a/folder2")]
    );
}

#[test]
fn test_one_file_makes_name_zip_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.txt");
    let text = "hello hello hello hello hello\n".repeat(1000);
    fs::write(&file, &text).unwrap();

    let report = compress(std::slice::from_ref(&file), dir.path());
    let archive = dir.path().join("notes.txt.zip");
    assert_eq!(report.created, std::slice::from_ref(&archive), "{report:?}");
    assert!(report.errors.is_empty() && !report.cancelled);
    // No temporary file is left
    assert_eq!(listing(dir.path()), ["notes.txt", "notes.txt.zip"]);

    assert!(fs::metadata(&archive).unwrap().len() < text.len() as u64 / 10);

    let entries = read_zip(&archive);
    assert_eq!(names(&entries), ["notes.txt"]);
    assert_eq!(entries["notes.txt"].data, text.as_bytes());
    assert_eq!(entries["notes.txt"].mode & 0o170000, 0o100000);
}

#[test]
fn test_folders_go_in_with_everything_in_them() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("project");
    fs::create_dir_all(folder.join("src/empty")).unwrap();
    fs::write(folder.join("README"), "read me").unwrap();
    fs::write(folder.join("src/main.rs"), "fn main() {}").unwrap();
    fs::write(folder.join("src/empty.txt"), "").unwrap();

    let report = compress(std::slice::from_ref(&folder), dir.path());
    let archive = dir.path().join("project.zip");
    assert_eq!(report.created, std::slice::from_ref(&archive), "{report:?}");

    let entries = read_zip(&archive);
    assert_eq!(
        names(&entries),
        [
            "project/",
            "project/README",
            "project/src/",
            "project/src/empty.txt",
            "project/src/empty/",
            "project/src/main.rs",
        ]
    );
    assert_eq!(entries["project/src/main.rs"].data, b"fn main() {}");
    assert!(entries["project/src/empty.txt"].data.is_empty());
    assert_eq!(entries["project/src/"].mode & 0o170000, 0o040000);
}

#[test]
fn test_several_items_make_archive_zip_without_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.txt");
    let b = dir.path().join("b");
    fs::write(&a, "a").unwrap();
    fs::create_dir(&b).unwrap();
    fs::write(b.join("c.txt"), "c").unwrap();
    fs::write(dir.path().join("Archive.zip"), "keep me").unwrap();

    let report = compress(&[a.clone(), b.clone()], dir.path());
    let archive = dir.path().join("Archive 2.zip");
    assert_eq!(report.created, std::slice::from_ref(&archive), "{report:?}");

    assert_eq!(
        fs::read_to_string(dir.path().join("Archive.zip")).unwrap(),
        "keep me"
    );
    assert_eq!(names(&read_zip(&archive)), ["a.txt", "b/", "b/c.txt"]);

    let report = compress(&[a, b], dir.path());
    assert_eq!(report.created, [dir.path().join("Archive 3.zip")]);
}

#[test]
fn test_one_item_clash_counts_up() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("foo");
    fs::write(&file, "data").unwrap();
    fs::write(dir.path().join("foo.zip"), "old").unwrap();

    let report = compress(std::slice::from_ref(&file), dir.path());
    assert_eq!(report.created, [dir.path().join("foo 2.zip")]);
    assert_eq!(
        fs::read_to_string(dir.path().join("foo.zip")).unwrap(),
        "old"
    );
}

#[test]
fn test_same_names_from_different_folders_both_go_in() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("x")).unwrap();
    fs::create_dir_all(dir.path().join("y")).unwrap();
    fs::write(dir.path().join("x/a.txt"), "x").unwrap();
    fs::write(dir.path().join("y/a.txt"), "y").unwrap();
    let sources = [dir.path().join("x/a.txt"), dir.path().join("y/a.txt")];

    let report = compress(&sources, dir.path());
    let entries = read_zip(&report.created[0]);
    assert_eq!(names(&entries), ["a copy.txt", "a.txt"]);
    assert_eq!(entries["a.txt"].data, b"x");
    assert_eq!(entries["a copy.txt"].data, b"y");
}

#[test]
fn test_links_go_in_as_links_never_followed() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("secret.txt"), "secret").unwrap();
    let folder = dir.path().join("folder");
    fs::create_dir(&folder).unwrap();
    symlink(&outside, folder.join("to-folder")).unwrap();
    symlink(outside.join("secret.txt"), folder.join("to-file")).unwrap();
    symlink("missing", folder.join("broken")).unwrap();

    let report = compress(std::slice::from_ref(&folder), dir.path());
    assert!(report.errors.is_empty(), "{report:?}");
    let entries = read_zip(&report.created[0]);
    assert_eq!(
        names(&entries),
        [
            "folder/",
            "folder/broken",
            "folder/to-file",
            "folder/to-folder"
        ]
    );
    for link in ["folder/broken", "folder/to-file", "folder/to-folder"] {
        assert_eq!(entries[link].mode & 0o170000, 0o120000, "{link}");
    }
    assert_eq!(
        entries["folder/to-file"].data,
        outside.join("secret.txt").as_os_str().as_encoded_bytes()
    );
    assert_eq!(entries["folder/broken"].data, b"missing");
    assert!(entries.values().all(|entry| entry.data != b"secret"));
}

#[test]
fn test_named_pipes_are_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("folder");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("a.txt"), "a").unwrap();
    let status = std::process::Command::new("mkfifo")
        .arg(folder.join("pipe"))
        .status()
        .unwrap();
    assert!(status.success());

    // Would block forever if the pipe were opened
    let report = compress(std::slice::from_ref(&folder), dir.path());
    assert!(report.errors.is_empty(), "{report:?}");
    assert_eq!(
        names(&read_zip(&report.created[0])),
        ["folder/", "folder/a.txt"]
    );
}

#[test]
fn test_permissions_are_kept_without_set_id_bits() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("run.sh");
    fs::write(&script, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o4755)).unwrap();

    let report = compress(std::slice::from_ref(&script), dir.path());
    let entries = read_zip(&report.created[0]);
    assert_eq!(entries["run.sh"].mode, 0o100755);
}

#[test]
fn test_cancelled_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("big.bin");
    fs::write(&file, vec![7u8; 2 * 1024 * 1024]).unwrap();
    let cancel = CancelFlag::new();

    let report = run_compress(
        &FileSystemLocal::new(),
        std::slice::from_ref(&file),
        dir.path(),
        &cancel,
        |progress| {
            if progress.bytes_done > 0 {
                cancel.cancel();
            }
        },
    );
    assert!(report.cancelled, "{report:?}");
    assert!(report.created.is_empty() && report.errors.is_empty());
    assert_eq!(listing(dir.path()), ["big.bin"]);
}

#[test]
fn test_unreadable_item_fails_and_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("folder");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("ok.txt"), "ok").unwrap();
    fs::write(folder.join("locked.txt"), "no").unwrap();
    let mut faulty = FaultyFs::local();
    faulty.fail_copies = vec!["locked.txt"];

    let report = run_compress(
        &faulty,
        std::slice::from_ref(&folder),
        dir.path(),
        &CancelFlag::new(),
        |_| {},
    );
    assert_eq!(report.errors.len(), 1, "{report:?}");
    assert!(report.created.is_empty());
    assert_eq!(listing(dir.path()), ["folder"]);
}

#[test]
fn test_failed_write_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("data.bin");

    let mut state = 0x2545_f491_4f6c_dd1du64;
    let bytes: Vec<u8> = (0..512 * 1024)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect();
    fs::write(&file, bytes).unwrap();
    let mut faulty = FaultyFs::local();
    faulty.fail_after_bytes = Some(64 * 1024);

    let report = run_compress(
        &faulty,
        std::slice::from_ref(&file),
        dir.path(),
        &CancelFlag::new(),
        |_| {},
    );
    assert_eq!(report.errors.len(), 1, "{report:?}");
    assert_eq!(listing(dir.path()), ["data.bin"]);
}

#[test]
fn test_progress_counts_items_and_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("folder");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("a"), vec![1u8; 1000]).unwrap();
    fs::write(folder.join("b"), vec![2u8; 3000]).unwrap();
    let mut last = JobProgress::default();

    let report = run_compress(
        &FileSystemLocal::new(),
        std::slice::from_ref(&folder),
        dir.path(),
        &CancelFlag::new(),
        |progress| last = progress.clone(),
    );
    assert_eq!(report.created.len(), 1);
    assert!(!last.preparing);
    assert_eq!((last.items_done, last.items_total), (3, 3));
    assert_eq!((last.bytes_done, last.bytes_total), (4000, 4000));
}

#[test]
fn test_remote_folders_compress_through_the_file_system() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("remote.txt");
    fs::write(&file, "over sftp").unwrap();
    let items = TaggedEntries::new(
        Arc::new(FaultyFs::remote()),
        [FileSystemEntry::new(file, None)],
    );

    let report = items
        .compress(dir.path().to_path_buf())
        .run(&CancelFlag::new(), |_| {});
    assert_eq!(report.created, [dir.path().join("remote.txt.zip")]);
    assert_eq!(
        read_zip(&report.created[0])["remote.txt"].data,
        b"over sftp"
    );
}

fn model() -> Fyndyr {
    static DATA_HOME: Once = Once::new();
    DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
    Fyndyr::default()
}

fn entry(path: &Path) -> FileSystemEntry {
    FileSystemEntry::new(path.to_path_buf(), None)
}

#[test]
fn test_menu_names_what_is_compressed() {
    let a = entry(Path::new("/f/notes.txt"));
    let b = entry(Path::new("/f/b"));
    let mut selected = HashSet::new();
    assert_eq!(
        compress_label(&a, &selected),
        "Compress \u{201c}notes.txt\u{201d}"
    );
    selected.insert(a.clone());
    selected.insert(b);
    assert_eq!(compress_label(&a, &selected), "Compress 2 Items");

    let c = entry(Path::new("/f/c"));
    assert_eq!(compress_label(&c, &selected), "Compress \u{201c}c\u{201d}");
    let long = entry(Path::new(
        "/f/a very long file name that goes on and on.txt",
    ));
    assert_eq!(
        compress_label(&long, &HashSet::new()),
        "Compress \u{201c}a very long file name that go\u{2026}\u{201d}"
    );
}

#[test]
fn test_compress_takes_the_selection_or_the_item_clicked() {
    let mut model = model();
    let a = entry(Path::new("/f/a"));
    let b = entry(Path::new("/f/b"));
    let c = entry(Path::new("/f/c"));
    model.selected_entries = [a.clone(), b.clone()].into_iter().collect();

    let mut targets = compress_targets(&a, &model);
    targets.sort_by(|x, y| x.path.cmp(&y.path));
    assert_eq!(targets, [a, b]);
    assert_eq!(compress_targets(&c, &model), [c]);
}

#[test]
fn test_compress_starts_a_job_and_selects_the_archive() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.txt");
    fs::write(&file, "x").unwrap();
    let mut model = model();
    model.active_entry = entry(dir.path());

    let _ = fyndyr::message_handlers::entry::compress(entry(&file), &mut model);
    assert_eq!(model.jobs.items().len(), 1);
    let job = &model.jobs.items()[0];
    assert_eq!(job.kind, JobKind::Compress);
    assert_eq!(job.title, "Compressing \u{201c}notes.txt\u{201d}");
    assert_eq!(JobKind::Compress.failure_title(), "Couldn't compress");

    let id = job.id;
    let archive = dir.path().join("notes.txt.zip");
    let _ = job_finished(
        id,
        TransferReport {
            created: vec![archive.clone()],
            ..Default::default()
        },
        &mut model,
    );
    assert!(model.jobs.is_empty());
    assert_eq!(
        model
            .selected_entries
            .iter()
            .map(|e| e.path.clone())
            .collect::<Vec<_>>(),
        [archive]
    );
}
