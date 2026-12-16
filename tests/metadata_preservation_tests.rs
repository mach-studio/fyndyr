#![cfg(any(target_os = "linux", target_os = "macos"))]
mod common;
use common::FaultyFs;
use fyndyr::file_systems::operations::FsErrorKind;
use fyndyr::file_systems::transfer_metadata::capture;
use fyndyr::services::file_ops::execute::{run_transfer, TransferReport};
use fyndyr::services::file_ops::plan::{Transfer, TransferSource};
use fyndyr::services::file_ops::progress::CancelFlag;
use std::ffi::CString;
use std::fs::{self, File, FileTimes};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

fn assert_copy_outcome(report: &TransferReport, moving: bool) {
    assert!(!report.cancelled, "{report:?}");
    if moving {
        assert_eq!(report.errors.len(), 1, "{report:?}");
        assert_eq!(report.errors[0].kind, FsErrorKind::SourceRetained);
        assert_eq!(report.created.len(), 1);
        assert!(report.errors[0].path.exists());
    } else {
        assert!(report.errors.is_empty(), "{report:?}");
    }
}

fn old_times(path: &Path) {
    let times = FileTimes::new()
        .set_accessed(UNIX_EPOCH + Duration::new(1_000_000_000, 123_456_789))
        .set_modified(UNIX_EPOCH + Duration::new(1_100_000_000, 987_654_321));
    File::open(path).unwrap().set_times(times).unwrap();
}

fn times(path: &Path) -> ((i64, i64), (i64, i64)) {
    let m = fs::symlink_metadata(path).unwrap();
    ((m.atime(), m.atime_nsec()), (m.mtime(), m.mtime_nsec()))
}

fn set_attribute(path: &Path, name: &str, value: &[u8]) -> std::io::Result<()> {
    let path = CString::new(path.as_os_str().as_bytes()).unwrap();
    let name = CString::new(name).unwrap();
    #[cfg(target_os = "linux")]
    // SAFETY: `path` and `name` are NUL-terminated CStrings that outlive the
    // call, and `value` is a live slice whose pointer and length are passed
    // together; the call only reads them.
    let result = unsafe {
        libc::lsetxattr(
            path.as_ptr(),
            name.as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
        )
    };
    #[cfg(target_os = "macos")]
    // SAFETY: `path` and `name` are NUL-terminated CStrings that outlive the
    // call, and `value` is a live slice whose pointer and length are passed
    // together; the call only reads them.
    let result = unsafe {
        libc::setxattr(
            path.as_ptr(),
            name.as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
            libc::XATTR_NOFOLLOW,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

fn transfer(
    fs: &FaultyFs<fyndyr::file_systems::local::FileSystemLocal>,
    source: &Path,
    dest: &Path,
    moving: bool,
) -> fyndyr::services::file_ops::execute::TransferReport {
    let operation = if moving {
        Transfer::MoveInto(dest)
    } else {
        Transfer::CopyInto(dest)
    };
    run_transfer(
        fs,
        fs,
        &[TransferSource {
            path: source.to_path_buf(),
            is_dir: source.is_dir(),
        }],
        operation,
        &CancelFlag::new(),
        |_| {},
    )
}

#[test]
fn file_and_directory_times_survive_preparation_and_postorder_copying() {
    for moving in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        let dest = dir.path().join("dest");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&dest).unwrap();
        let file = source.join("file");
        fs::write(&file, "contents").unwrap();
        old_times(&file);
        old_times(&source);
        let expected_file = times(&file);
        let expected_dir = times(&source);
        let mut fs = FaultyFs::local();
        fs.cross_device_rename = moving;
        let report = transfer(&fs, &source, &dest, moving);
        assert_copy_outcome(&report, moving);
        assert_eq!(times(&dest.join("source/file")), expected_file);
        assert_eq!(times(&dest.join("source")), expected_dir);
        assert!(source.exists());
    }
}

#[test]
fn extended_attributes_survive_copy_and_cross_device_move() {
    let key = if cfg!(target_os = "linux") {
        "user.fyndyr-test"
    } else {
        "com.fyndyr.test"
    };
    for moving in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("file");
        let dest = dir.path().join("dest");
        fs::write(&source, "contents").unwrap();
        fs::create_dir(&dest).unwrap();
        if let Err(e) = set_attribute(&source, key, b"binary\0metadata") {
            if e.raw_os_error() == Some(libc::ENOTSUP) {
                eprintln!("xattr test skipped: temporary filesystem lacks xattrs");
                return;
            }
            panic!("setting test xattr: {e}");
        }
        let mut fs = FaultyFs::local();
        fs.cross_device_rename = moving;
        let report = transfer(&fs, &source, &dest, moving);
        assert_copy_outcome(&report, moving);
        let result = capture(&dest.join("file")).unwrap().local.unwrap();
        assert!(result
            .attributes
            .iter()
            .any(|(k, v)| k.as_slice() == key.as_bytes() && v.as_slice() == b"binary\0metadata"));
    }
}

#[test]
fn metadata_failure_keeps_the_original_and_discards_the_partial_move() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("file");
    let dest = dir.path().join("dest");
    fs::write(&source, "original").unwrap();
    fs::create_dir(&dest).unwrap();
    let mut fs = FaultyFs::local();
    fs.cross_device_rename = true;
    fs.fail_metadata = true;
    let report = transfer(&fs, &source, &dest, true);
    assert_eq!(report.errors[0].kind, FsErrorKind::PermissionDenied);
    assert!(report.created.is_empty());
    assert_eq!(std::fs::read_to_string(&source).unwrap(), "original");
    assert!(!dest.join("file").exists());
}

#[test]
fn moves_retain_ownership_and_special_modes_but_copies_drop_special_bits() {
    for moving in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("file");
        let dest = dir.path().join("dest");
        fs::write(&source, "contents").unwrap();
        fs::create_dir(&dest).unwrap();
        fs::set_permissions(&source, fs::Permissions::from_mode(0o4755)).unwrap();
        let before = fs::symlink_metadata(&source).unwrap();
        let mut fs = FaultyFs::local();
        fs.cross_device_rename = moving;
        let report = transfer(&fs, &source, &dest, moving);
        assert_copy_outcome(&report, moving);
        let after = std::fs::symlink_metadata(dest.join("file")).unwrap();
        if moving {
            assert_eq!((after.uid(), after.gid()), (before.uid(), before.gid()));
            assert_eq!(after.mode() & 0o7777, before.mode() & 0o7777);
        } else {
            assert_eq!(after.mode() & 0o7000, 0);
        }
    }
}

#[test]
fn copying_link_metadata_never_changes_its_target() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    let link = dir.path().join("link");
    let dest = dir.path().join("dest");
    fs::write(&target, "untouched").unwrap();
    old_times(&target);
    let before = times(&target);
    symlink(&target, &link).unwrap();
    fs::create_dir(&dest).unwrap();
    let (atime_before, mtime) = times(&link);
    let report = transfer(&FaultyFs::local(), &link, &dest, false);
    assert!(report.errors.is_empty(), "{report:?}");
    let copied = dest.join("link");
    // Read before anything below reads the copy, which can bump its atime
    let (atime, copied_mtime) = times(&copied);

    assert_eq!(fs::read_link(&copied).unwrap(), target);
    assert_eq!(times(&target), before);
    // mtime is kept exactly. atime isn't compared exactly, since reading the link can bump it;
    // it is never older than the original's before the copy.
    assert_eq!(copied_mtime, mtime);
    assert!(
        atime >= atime_before,
        "{atime:?} is older than the link's {atime_before:?}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn linux_access_and_default_acls_survive_a_directory_move() {
    // Linux POSIX ACL xattr format: version 2, followed by (tag, perms, id)
    let mut acl = 2u32.to_le_bytes().to_vec();
    // SAFETY: geteuid takes no arguments and touches no memory.
    let uid = unsafe { libc::geteuid() };
    for (tag, perms, id) in [
        (1u16, 7u16, u32::MAX),
        (2, 4, uid),
        (4, 0, u32::MAX),
        (16, 4, u32::MAX),
        (32, 0, u32::MAX),
    ] {
        acl.extend_from_slice(&tag.to_le_bytes());
        acl.extend_from_slice(&perms.to_le_bytes());
        acl.extend_from_slice(&id.to_le_bytes());
    }
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source");
    let dest = dir.path().join("dest");
    fs::create_dir(&source).unwrap();
    fs::create_dir(&dest).unwrap();
    for key in ["system.posix_acl_access", "system.posix_acl_default"] {
        if let Err(e) = set_attribute(&source, key, &acl) {
            if e.raw_os_error() == Some(libc::ENOTSUP) {
                eprintln!("ACL test skipped: temporary filesystem lacks POSIX ACLs");
                return;
            }
            panic!("setting test ACL: {e}");
        }
    }
    fs::write(source.join("file"), "contents").unwrap();
    let mut fs = FaultyFs::local();
    fs.cross_device_rename = true;
    let report = transfer(&fs, &source, &dest, true);
    assert_copy_outcome(&report, true);
    let result = capture(&dest.join("source")).unwrap().local.unwrap();
    for key in ["system.posix_acl_access", "system.posix_acl_default"] {
        assert!(result
            .attributes
            .iter()
            .any(|(k, v)| k.as_slice() == key.as_bytes() && v == &acl));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn macos_acl_survives_a_file_move() {
    use std::process::Command;
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("file");
    let dest = dir.path().join("dest");
    fs::write(&source, "contents").unwrap();
    fs::create_dir(&dest).unwrap();
    assert!(Command::new("/bin/chmod")
        .arg("+a")
        .arg("everyone allow read")
        .arg(&source)
        .status()
        .unwrap()
        .success());
    let acl_lines = |path: &Path| {
        let result = Command::new("/bin/ls")
            .arg("-lde")
            .arg(path)
            .output()
            .unwrap();
        assert!(result.status.success());
        String::from_utf8(result.stdout)
            .unwrap()
            .lines()
            .skip(1)
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let before = acl_lines(&source);
    assert!(!before.is_empty());
    let mut fs = FaultyFs::local();
    fs.cross_device_rename = true;
    let report = transfer(&fs, &source, &dest, true);
    assert_copy_outcome(&report, true);
    assert_eq!(acl_lines(&dest.join("file")), before);
}
