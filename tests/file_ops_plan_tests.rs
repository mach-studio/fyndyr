use fyndyr::file_systems::operations::*;
use fyndyr::services::file_ops::plan::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

fn source(path: &str, is_dir: bool) -> TransferSource {
    TransferSource {
        path: PathBuf::from(path),
        is_dir,
    }
}

fn existing(paths: &[&str]) -> impl FnMut(&Path) -> FsResult<bool> {
    let set: HashSet<PathBuf> = paths.iter().map(PathBuf::from).collect();
    move |path| Ok(set.contains(path))
}

fn targets(steps: &[TransferStep]) -> Vec<&str> {
    steps.iter().map(|s| s.to.to_str().unwrap()).collect()
}

#[test]
fn test_copy_into_another_folder_keeps_names() {
    let steps = plan_transfer(
        &[source("/a/x.txt", false), source("/a/Photos", true)],
        Transfer::CopyInto(Path::new("/b")),
        existing(&[]),
    )
    .unwrap();
    assert_eq!(targets(&steps), ["/b/x.txt", "/b/Photos"]);
    assert_eq!(steps[0].from, PathBuf::from("/a/x.txt"));
}

#[test]
fn test_copy_onto_taken_names_adds_copy() {
    let steps = plan_transfer(
        &[source("/a/x.txt", false)],
        Transfer::CopyInto(Path::new("/b")),
        existing(&["/b/x.txt", "/b/x copy.txt"]),
    )
    .unwrap();
    assert_eq!(targets(&steps), ["/b/x copy 2.txt"]);
}

#[test]
fn test_paste_into_the_same_folder_makes_a_copy() {
    let steps = plan_transfer(
        &[source("/a/x.txt", false)],
        Transfer::CopyInto(Path::new("/a")),
        existing(&["/a/x.txt"]),
    )
    .unwrap();
    assert_eq!(targets(&steps), ["/a/x copy.txt"]);
}

#[test]
fn test_same_names_in_one_batch_get_distinct_targets() {
    let steps = plan_transfer(
        &[source("/a/x.txt", false), source("/c/x.txt", false)],
        Transfer::CopyInto(Path::new("/b")),
        existing(&[]),
    )
    .unwrap();
    assert_eq!(targets(&steps), ["/b/x.txt", "/b/x copy.txt"]);
}

#[test]
fn test_folder_into_itself_is_refused() {
    for folder in ["/a/Photos", "/a/Photos/2024", "/a/Photos/2024/june"] {
        let error = plan_transfer(
            &[source("/a/x.txt", false), source("/a/Photos", true)],
            Transfer::CopyInto(Path::new(folder)),
            existing(&[]),
        )
        .unwrap_err();
        assert_eq!(error.kind, FsErrorKind::IntoItself, "{folder}");
        assert_eq!(error.path, PathBuf::from("/a/Photos"));
    }

    assert!(plan_transfer(
        &[source("/a/Photos", true)],
        Transfer::CopyInto(Path::new("/a/Photos2")),
        existing(&[]),
    )
    .is_ok());
    let error = plan_transfer(
        &[source("/a/Photos", true)],
        Transfer::MoveInto(Path::new("/a/Photos/sub")),
        existing(&[]),
    )
    .unwrap_err();
    assert_eq!(error.kind, FsErrorKind::IntoItself);
}

#[test]
fn test_duplicate_goes_next_to_each_source() {
    let steps = plan_transfer(
        &[source("/a/x.txt", false), source("/c/d/Folder", true)],
        Transfer::Duplicate,
        existing(&["/a/x.txt", "/a/x copy.txt", "/c/d/Folder"]),
    )
    .unwrap();
    assert_eq!(targets(&steps), ["/a/x copy 2.txt", "/c/d/Folder copy"]);
}

#[test]
fn test_move_within_the_same_folder_does_nothing() {
    let steps = plan_transfer(
        &[source("/a/x.txt", false), source("/c/y.txt", false)],
        Transfer::MoveInto(Path::new("/a")),
        existing(&["/a/x.txt"]),
    )
    .unwrap();
    assert_eq!(targets(&steps), ["/a/y.txt"]);
}

#[test]
fn test_errors_asking_existence_count_as_taken() {
    let mut calls = 0;
    let steps = plan_transfer(
        &[source("/a/x.txt", false)],
        Transfer::CopyInto(Path::new("/b")),
        |path: &Path| {
            calls += 1;
            if path == Path::new("/b/x.txt") {
                Err(FsError::new(FsErrorKind::PermissionDenied, path, "no"))
            } else {
                Ok(false)
            }
        },
    )
    .unwrap();
    assert_eq!(targets(&steps), ["/b/x copy.txt"]);
    assert_eq!(calls, 2);
}

#[test]
fn test_copy_across_file_systems_is_never_into_itself() {
    let sources = [TransferSource {
        path: PathBuf::from("/home/me/Photos"),
        is_dir: true,
    }];
    let steps = plan_transfer(
        &sources,
        Transfer::CopyAcross(Path::new("/home/me/Photos/2024")),
        |_| Ok(false),
    )
    .unwrap();
    assert_eq!(steps[0].to, PathBuf::from("/home/me/Photos/2024/Photos"));
}
