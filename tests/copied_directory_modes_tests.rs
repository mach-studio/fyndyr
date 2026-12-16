#![cfg(unix)]
mod common;
use common::FaultyFs;
use fyndyr::file_systems::local::FileSystemLocal;
use fyndyr::file_systems::operations::FsErrorKind;
use fyndyr::services::file_ops::execute::run_transfer;
use fyndyr::services::file_ops::plan::{Transfer, TransferSource};
use fyndyr::services::file_ops::progress::CancelFlag;
use std::fs;
use std::os::unix::fs::PermissionsExt;

#[test]
fn private_directories_stay_private_when_copied_or_moved_across_devices() {
    for moving in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("private");
        let target = dir.path().join("target");
        fs::create_dir(&source).unwrap();
        fs::set_permissions(&source, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(source.join("secret"), "secret").unwrap();
        fs::create_dir(&target).unwrap();
        let mut fs = FaultyFs::local();
        fs.cross_device_rename = moving;
        let operation = if moving {
            Transfer::MoveInto(&target)
        } else {
            Transfer::CopyInto(&target)
        };
        let report = run_transfer(
            &fs,
            &fs,
            &[TransferSource {
                path: source.clone(),
                is_dir: true,
            }],
            operation,
            &CancelFlag::new(),
            |_| {},
        );
        if moving {
            assert_eq!(report.errors.len(), 1, "{report:?}");
            assert_eq!(report.errors[0].kind, FsErrorKind::SourceRetained);
        } else {
            assert!(report.errors.is_empty(), "{report:?}");
        }
        let mode = std::fs::metadata(target.join("private"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode & 0o077, 0);
        assert!(target.join("private/secret").is_file());
        assert!(source.exists());
    }
}

#[test]
fn directory_copy_drops_special_bits() {
    use fyndyr::file_systems::operations::FileSystem;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("copy");
    let fs = FileSystemLocal::new();
    fs.create_copy_dir(&path, 0o1777).unwrap();
    fs.finish_copy_dir(&path, 0o1777).unwrap();
    assert_eq!(
        std::fs::metadata(path).unwrap().permissions().mode() & 0o7000,
        0
    );
}
