//! Isolated freedesktop fixtures; never calls the operating system Trash API.
use fyndyr::services::trash_restore::HomeTrash;
use std::fs;
use std::path::{Path, PathBuf};

struct Fixture {
    _temp: tempfile::TempDir,
    files: PathBuf,
    info: PathBuf,
    outside: PathBuf,
    trash: HomeTrash,
}

fn encode(path: &Path) -> String {
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt;
        path.as_os_str().as_bytes().to_vec()
    };
    #[cfg(not(unix))]
    let bytes = path.to_string_lossy().as_bytes().to_vec();
    bytes.iter().map(|byte| format!("%{byte:02X}")).collect()
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let files = temp.path().join("Trash/files");
        let info = temp.path().join("Trash/info");
        let outside = temp.path().join("original");
        fs::create_dir_all(&files).unwrap();
        fs::create_dir_all(&info).unwrap();
        fs::create_dir(&outside).unwrap();
        let trash = HomeTrash::from_files(files.clone());
        Self {
            _temp: temp,
            files,
            info,
            outside,
            trash,
        }
    }

    fn item(&self, name: &str, destination: &Path) -> PathBuf {
        let item = self.files.join(name);
        fs::write(&item, b"saved content").unwrap();
        self.record(
            name,
            &format!(
                "Path={}\nDeletionDate=2026-10-29T13:14:15\n",
                encode(destination)
            ),
        );
        item
    }

    fn record(&self, name: &str, fields: &str) {
        fs::write(
            self.info.join(format!("{name}.trashinfo")),
            format!("[Trash Info]\n{fields}"),
        )
        .unwrap();
    }

    fn assert_kept(&self, item: &Path) {
        assert!(fs::symlink_metadata(item).is_ok());
        let mut name = item.file_name().unwrap().to_os_string();
        name.push(".trashinfo");
        assert!(fs::symlink_metadata(self.info.join(name)).is_ok());
    }
}

#[test]
fn restore_uses_recorded_name_and_preserves_inode_and_mode() {
    let f = Fixture::new();
    let destination = f.outside.join("original name+%.txt");
    let item = f.item("collision-name.7", &destination);
    #[cfg(unix)]
    let before = {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&item, fs::Permissions::from_mode(0o640)).unwrap();
        fs::symlink_metadata(&item).unwrap()
    };
    // Restore returns the resolved destination; macOS /var is an alias for /private/var
    let expected = fs::canonicalize(&f.outside)
        .unwrap()
        .join(destination.file_name().unwrap());
    assert_eq!(f.trash.restore(&item).unwrap(), expected);
    assert_eq!(fs::read(&destination).unwrap(), b"saved content");
    assert!(!item.exists());
    assert!(!f.info.join("collision-name.7.trashinfo").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let after = fs::symlink_metadata(&destination).unwrap();
        assert_eq!(
            (
                before.dev(),
                before.ino(),
                before.mode(),
                before.mtime(),
                before.mtime_nsec()
            ),
            (
                after.dev(),
                after.ino(),
                after.mode(),
                after.mtime(),
                after.mtime_nsec()
            )
        );
    }
}

#[test]
fn occupied_destination_preserves_both_versions_and_metadata() {
    let f = Fixture::new();
    let destination = f.outside.join("taken");
    let item = f.item("item", &destination);
    fs::write(&destination, b"existing").unwrap();
    let error = f.trash.restore(&item).unwrap_err();
    assert!(error.message.contains("already exists"));
    assert!(error.message.contains(&destination.display().to_string()));
    f.assert_kept(&item);
    assert_eq!(fs::read(destination).unwrap(), b"existing");
}

#[test]
fn missing_parent_is_not_recreated_and_the_pair_is_kept() {
    let f = Fixture::new();
    let destination = f.outside.join("unmounted/file");
    let item = f.item("item", &destination);
    assert!(f
        .trash
        .restore(&item)
        .unwrap_err()
        .message
        .contains("unavailable"));
    assert!(!destination.parent().unwrap().exists());
    f.assert_kept(&item);
}

#[test]
fn relative_paths_are_based_on_data_home_and_plus_is_literal() {
    let f = Fixture::new();
    let item = f.item("item", &f.outside.join("unused"));
    f.record(
        "item",
        "Path=original/a+b%20c\nDeletionDate=2026-10-29T13:14:15\n",
    );
    let details = f.trash.details(&item).unwrap();
    assert_eq!(details.original_path, f.outside.join("a+b c"));
    assert_eq!(details.deletion_date, "2026-10-29T13:14:15");
    f.trash.restore(&item).unwrap();
    assert!(f.outside.join("a+b c").is_file());
}

#[test]
fn malformed_records_are_refused_without_changes() {
    let cases = [
        "Path=\nDeletionDate=2026-10-29T13:14:15\n",
        "Path=%GG\nDeletionDate=2026-10-29T13:14:15\n",
        "Path=%2\nDeletionDate=2026-10-29T13:14:15\n",
        "Path=a%00b\nDeletionDate=2026-10-29T13:14:15\n",
        "Path=../outside\nDeletionDate=2026-10-29T13:14:15\n",
        "Path=%2Ftmp%2F..%2Foutside\nDeletionDate=2026-10-29T13:14:15\n",
        "Path=/\nDeletionDate=2026-10-29T13:14:15\n",
        "DeletionDate=2026-10-29T13:14:15\n",
        "Path=original/file\n",
        "Path=original/file\nDeletionDate=2026-02-30T13:14:15\n",
        "Path=original/file\nDeletionDate=2026-10-29T13:14:15Z\n",
    ];
    for fields in cases {
        let f = Fixture::new();
        let item = f.item("item", &f.outside.join("file"));
        f.record("item", fields);
        assert!(f.trash.restore(&item).is_err(), "accepted {fields:?}");
        f.assert_kept(&item);
        assert!(!f.outside.join("file").exists());
    }
}

#[test]
fn header_and_size_are_checked_and_missing_metadata_never_guesses() {
    let f = Fixture::new();
    let item = f.item("item", &f.outside.join("file"));
    let record = f.info.join("item.trashinfo");
    fs::write(
        &record,
        "[Not Trash]\nPath=original/file\nDeletionDate=2026-10-29T13:14:15\n",
    )
    .unwrap();
    assert!(f.trash.restore(&item).is_err());
    f.assert_kept(&item);
    fs::write(&record, vec![b'x'; 65 * 1024]).unwrap();
    assert!(f.trash.restore(&item).is_err());
    f.assert_kept(&item);
    fs::remove_file(record).unwrap();
    assert!(f
        .trash
        .restore(&item)
        .unwrap_err()
        .message
        .contains("metadata"));
    assert!(item.exists());
    assert!(!f.outside.join("file").exists());
}

#[test]
fn first_keys_win_unknown_lines_are_ignored_and_crlf_is_supported() {
    let f = Fixture::new();
    let item = f.item("item", &f.outside.join("unused"));
    fs::write(f.info.join("item.trashinfo"), b"[Trash Info]\r\nUnknown=value\r\nPath=original/first\r\nPath=original/second\r\nDeletionDate=2026-10-29T13:14:15\r\nDeletionDate=bad\r\n").unwrap();
    f.trash.restore(&item).unwrap();
    assert!(f.outside.join("first").is_file());
    assert!(!f.outside.join("second").exists());
}

#[test]
fn nested_items_and_items_outside_the_bin_are_refused() {
    let f = Fixture::new();
    let folder = f.files.join("folder");
    fs::create_dir(&folder).unwrap();
    let child = folder.join("child");
    fs::write(&child, b"child").unwrap();
    assert!(!f.trash.is_item(&child));
    assert!(f.trash.restore(&child).is_err());
    let outside = f.outside.join("outside");
    fs::write(&outside, b"keep").unwrap();
    assert!(f.trash.restore(&outside).is_err());
    assert!(child.exists() && outside.exists());
}

#[test]
fn whole_directory_is_restored_with_its_children() {
    let f = Fixture::new();
    let destination = f.outside.join("folder");
    let item = f.item("item", &destination);
    fs::remove_file(&item).unwrap();
    fs::create_dir(&item).unwrap();
    fs::write(item.join("child"), b"child").unwrap();
    f.trash.restore(&item).unwrap();
    assert_eq!(fs::read(destination.join("child")).unwrap(), b"child");
    assert!(!f.info.join("item.trashinfo").exists());
}

#[test]
fn destination_inside_trash_is_refused() {
    let f = Fixture::new();
    let item = f.item("item", &f.info.join("new-record"));
    assert!(f.trash.restore(&item).is_err());
    f.assert_kept(&item);
    assert!(!f.info.join("new-record").exists());
}

#[cfg(unix)]
#[test]
fn broken_destination_link_is_a_conflict_and_payload_link_is_not_followed() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let destination = f.outside.join("link");
    let item = f.item("item", &destination);
    symlink("missing", &destination).unwrap();
    assert!(f.trash.restore(&item).is_err());
    f.assert_kept(&item);
    assert_eq!(fs::read_link(&destination).unwrap(), Path::new("missing"));
    fs::remove_file(&destination).unwrap();
    fs::remove_file(&item).unwrap();
    symlink("still-missing", &item).unwrap();
    f.trash.restore(&item).unwrap();
    assert_eq!(
        fs::read_link(destination).unwrap(),
        Path::new("still-missing")
    );
}

#[cfg(unix)]
#[test]
fn metadata_links_and_directory_links_are_rejected() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let item = f.item("item", &f.outside.join("restored"));
    let record = f.info.join("item.trashinfo");
    let external_record = f.outside.join("record");
    fs::rename(&record, &external_record).unwrap();
    symlink(&external_record, &record).unwrap();
    assert!(f.trash.restore(&item).is_err());
    assert!(external_record.exists() && item.exists());
    fs::remove_file(record).unwrap();
    fs::remove_dir(&f.info).unwrap();
    symlink(&f.outside, &f.info).unwrap();
    assert!(f.trash.restore(&item).is_err());
    assert!(external_record.exists() && item.exists());
}

#[cfg(unix)]
#[test]
fn destination_ancestor_alias_into_trash_is_rejected() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let alias = f.outside.join("alias");
    symlink(&f.files, &alias).unwrap();
    let item = f.item("item", &alias.join("new"));
    assert!(f.trash.restore(&item).is_err());
    f.assert_kept(&item);
    assert!(!f.files.join("new").exists());
}

#[cfg(unix)]
#[test]
fn non_utf8_original_names_survive_percent_decoding() {
    use std::os::unix::ffi::OsStringExt;
    let f = Fixture::new();
    let destination = f
        .outside
        .join(std::ffi::OsString::from_vec(vec![b'a', 0xff, b'b']));
    let item = f.item("item", &destination);
    assert_eq!(f.trash.details(&item).unwrap().original_path, destination);
    // Decoding must preserve the bytes on every Unix; whether the name can be created depends on the file system
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&destination)
    {
        Ok(probe) => {
            drop(probe);
            fs::remove_file(&destination).unwrap();
            f.trash.restore(&item).unwrap();
            assert!(destination.is_file());
        }
        Err(error) if error.raw_os_error() == Some(libc::EILSEQ) => {
            assert!(f.trash.restore(&item).is_err());
            f.assert_kept(&item);
            assert!(!destination.exists());
        }
        Err(error) => panic!("unexpected filename probe failure: {error}"),
    }
}
