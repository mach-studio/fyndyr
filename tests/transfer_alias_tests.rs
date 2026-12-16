#![cfg(unix)]
use fyndyr::file_systems::local::FileSystemLocal;
use fyndyr::file_systems::operations::FsErrorKind;
use fyndyr::services::file_ops::execute::run_transfer;
use fyndyr::services::file_ops::plan::{Transfer, TransferSource};
use fyndyr::services::file_ops::progress::CancelFlag;
use std::fs;
use std::os::unix::fs::symlink;

#[test]
fn transfers_reject_a_destination_aliased_inside_the_source_before_writing() {
    for moving in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("keep"), "original").unwrap();
        let alias = dir.path().join("alias");
        symlink(&source, &alias).unwrap();
        let fs = FileSystemLocal::new();
        // Metadata-free UI entries must not bypass the ancestry check
        let sources = [TransferSource {
            path: source.clone(),
            is_dir: false,
        }];
        let transfer = if moving {
            Transfer::MoveInto(&alias)
        } else {
            Transfer::CopyInto(&alias)
        };
        let report = run_transfer(&fs, &fs, &sources, transfer, &CancelFlag::new(), |_| {});
        assert_eq!(report.errors[0].kind, FsErrorKind::IntoItself);
        assert!(report.created.is_empty());
        assert_eq!(std::fs::read_dir(&source).unwrap().count(), 1);
        assert_eq!(
            std::fs::read_to_string(source.join("keep")).unwrap(),
            "original"
        );
    }
}
