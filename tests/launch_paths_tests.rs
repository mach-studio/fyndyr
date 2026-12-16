//! Launch parsing reads only temporary fixtures and never starts GUI processes.
use fyndyr::app::launch::LaunchPlan;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

fn resolved(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap()
}

#[test]
fn no_arguments_or_only_a_separator_preserve_normal_startup() {
    for args in [vec![], vec![OsString::from("--")]] {
        let plan = LaunchPlan::from_args(args);
        assert!(plan.folders.is_empty());
        assert!(plan.problems.is_empty());
    }
}

#[test]
fn every_distinct_requested_folder_is_kept_in_argument_order() {
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("first");
    let second = root.path().join("second");
    fs::create_dir(&first).unwrap();
    fs::create_dir(&second).unwrap();
    let plan = LaunchPlan::from_args([
        second.clone().into_os_string(),
        first.clone().into_os_string(),
    ]);
    assert_eq!(plan.folders, [resolved(&second), resolved(&first)]);
    assert!(plan.problems.is_empty());
}

#[test]
fn several_files_in_one_folder_do_not_create_duplicate_windows() {
    let root = tempfile::tempdir().unwrap();
    let a = root.path().join("one.txt");
    let b = root.path().join("two.txt");
    fs::write(&a, b"one").unwrap();
    fs::write(&b, b"two").unwrap();
    let plan = LaunchPlan::from_args([
        a.into_os_string(),
        b.into_os_string(),
        root.path().as_os_str().to_owned(),
    ]);
    assert_eq!(plan.folders, [resolved(root.path())]);
}

#[test]
fn files_in_different_folders_open_both_containing_folders() {
    let root = tempfile::tempdir().unwrap();
    let a = root.path().join("one");
    let b = root.path().join("two");
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    fs::write(a.join("file"), b"one").unwrap();
    fs::write(b.join("file"), b"two").unwrap();
    let plan = LaunchPlan::from_args([
        a.join("file").into_os_string(),
        b.join("file").into_os_string(),
    ]);
    assert_eq!(plan.folders, [resolved(&a), resolved(&b)]);
}

#[test]
fn spaces_quotes_and_unicode_remain_literal_path_characters() {
    let root = tempfile::tempdir().unwrap();
    let paths: Vec<_> = [
        "My Projects",
        "Résumé 日本語",
        "quote' and \"double\"",
        "literal $HOME ; percent%",
    ]
    .into_iter()
    .map(|name| root.path().join(name))
    .collect();
    for path in &paths {
        fs::create_dir(path).unwrap();
    }
    let plan = LaunchPlan::from_args(paths.iter().map(|path| path.as_os_str().to_owned()));
    assert_eq!(
        plan.folders,
        paths.iter().map(|path| resolved(path)).collect::<Vec<_>>()
    );
    assert!(plan.problems.is_empty());
}

#[test]
fn invalid_paths_are_reported_without_losing_later_valid_paths() {
    let root = tempfile::tempdir().unwrap();
    let missing = root.path().join("missing");
    let plan = LaunchPlan::from_args([
        missing.clone().into_os_string(),
        root.path().as_os_str().to_owned(),
    ]);
    assert_eq!(plan.folders, [resolved(root.path())]);
    assert_eq!(plan.problems.len(), 1);
    assert!(plan.problems[0].contains(&missing.display().to_string()));
}

#[test]
fn separator_and_a_folder_named_like_an_option_are_supported() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("--");
    fs::create_dir(&folder).unwrap();
    let plan = LaunchPlan::from_args([OsString::from("--"), folder.clone().into_os_string()]);
    assert_eq!(plan.folders, [resolved(&folder)]);
    assert!(plan.problems.is_empty());
}

#[test]
fn lexical_aliases_are_deduplicated_after_resolution() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("child")).unwrap();
    let plan = LaunchPlan::from_args([
        root.path().as_os_str().to_owned(),
        root.path().join("child/..").into_os_string(),
    ]);
    assert_eq!(plan.folders, [resolved(root.path())]);
}

#[cfg(unix)]
#[test]
fn symbolic_links_to_the_same_folder_are_deduplicated() {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("folder");
    let alias = root.path().join("alias");
    fs::create_dir(&folder).unwrap();
    symlink(&folder, &alias).unwrap();
    let plan = LaunchPlan::from_args([folder.clone().into_os_string(), alias.into_os_string()]);
    assert_eq!(plan.folders, [resolved(&folder)]);
}
