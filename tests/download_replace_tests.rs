use fyndyr::services::file_ops::execute::*;
use std::fs;
use std::io;
use std::path::Path;

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Returns an older download "report" (a folder with one file) and a finished new one next to it, as a folder or file.
fn older_and_new(new_is_dir: bool) -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let to = dir.path().join("report");
    fs::create_dir(&to).unwrap();
    fs::write(to.join("old.txt"), "old").unwrap();
    let partial = dir.path().join(".report.1234.part");
    if new_is_dir {
        fs::create_dir(&partial).unwrap();
        fs::write(partial.join("new.txt"), "new").unwrap();
    } else {
        fs::write(&partial, "new").unwrap();
    }
    (dir, to, partial)
}

/// Renames normally, except the `failing`th one (from 1).
fn failing_rename(failing: usize) -> impl FnMut(&Path, &Path, Existing) -> io::Result<()> {
    let mut count = 0;
    move |from, to, existing| {
        count += 1;
        if count == failing {
            Err(io::Error::other("injected failure"))
        } else {
            system_rename(from, to, existing)
        }
    }
}

fn assert_older_copy_intact(dir: &Path, to: &Path) {
    assert_eq!(names(dir), ["report"]);
    assert_eq!(names(to), ["old.txt"]);
    assert_eq!(fs::read_to_string(to.join("old.txt")).unwrap(), "old");
}

#[test]
fn test_a_folder_download_replaces_an_older_folder() {
    let (dir, to, partial) = older_and_new(true);

    replace_with(&partial, &to, system_rename).unwrap();

    assert_eq!(names(dir.path()), ["report"]);
    assert_eq!(names(&to), ["new.txt"]);
}

#[test]
fn test_a_failed_swap_puts_the_older_folder_back() {
    let (dir, to, partial) = older_and_new(true);

    // 1: older copy moved aside, 2: download moved in (fails), 3: put back
    let error = replace_with(&partial, &to, failing_rename(2)).unwrap_err();

    assert!(error.to_string().contains("injected failure"), "{error}");
    assert_older_copy_intact(dir.path(), &to);
}

#[test]
fn test_a_failure_moving_the_older_folder_aside_changes_nothing() {
    let (dir, to, partial) = older_and_new(true);

    assert!(replace_with(&partial, &to, failing_rename(1)).is_err());

    assert_older_copy_intact(dir.path(), &to);
}

#[test]
fn test_a_file_download_can_replace_an_older_folder() {
    let (dir, to, partial) = older_and_new(false);

    replace_with(&partial, &to, system_rename).unwrap();

    assert_eq!(names(dir.path()), ["report"]);
    assert_eq!(fs::read_to_string(&to).unwrap(), "new");
}

#[test]
fn test_a_failed_file_over_folder_swap_puts_the_folder_back() {
    let (dir, to, partial) = older_and_new(false);

    assert!(replace_with(&partial, &to, failing_rename(2)).is_err());

    assert_older_copy_intact(dir.path(), &to);
}

#[test]
fn test_a_folder_download_can_replace_an_older_file() {
    let dir = tempfile::tempdir().unwrap();
    let to = dir.path().join("report");
    fs::write(&to, "old").unwrap();
    let partial = dir.path().join(".report.1234.part");
    fs::create_dir(&partial).unwrap();

    replace_with(&partial, &to, system_rename).unwrap();

    assert_eq!(names(dir.path()), ["report"]);
    assert!(to.is_dir());
}

#[test]
fn test_a_failed_file_over_file_replacement_keeps_the_older_file() {
    let dir = tempfile::tempdir().unwrap();
    let to = dir.path().join("report.txt");
    fs::write(&to, "old").unwrap();
    let partial = dir.path().join(".report.txt.1234.part");
    fs::write(&partial, "new").unwrap();

    assert!(replace_with(&partial, &to, failing_rename(1)).is_err());

    assert_eq!(names(dir.path()), ["report.txt"]);
    assert_eq!(fs::read_to_string(&to).unwrap(), "old");
}

#[test]
fn test_an_older_copy_that_cant_be_put_back_is_kept_and_named() {
    let (dir, to, partial) = older_and_new(true);
    let mut count = 0;

    let error = replace_with(&partial, &to, |from: &Path, to: &Path, existing| {
        count += 1;
        match count {
            1 => system_rename(from, to, existing),
            _ => Err(io::Error::other("injected failure")),
        }
    })
    .unwrap_err();

    let kept = names(dir.path());
    assert_eq!(kept.len(), 1);
    let backup = dir.path().join(&kept[0]);
    assert!(kept[0].starts_with(".report.") && kept[0].ends_with(".old"));
    assert!(
        error.to_string().contains(&*backup.to_string_lossy()),
        "{error}"
    );
    assert_eq!(names(&backup), ["old.txt"]);
}

#[test]
fn test_an_item_appearing_during_the_swap_is_not_replaced() {
    let (dir, to, partial) = older_and_new(true);
    let mut count = 0;

    let result = replace_with(&partial, &to, |from: &Path, dest: &Path, existing| {
        count += 1;
        if count == 2 {
            fs::write(dest, "someone else's").unwrap();
        }
        system_rename(from, dest, existing)
    });

    assert!(result.is_err());
    assert_eq!(fs::read_to_string(&to).unwrap(), "someone else's");
    let backup: Vec<String> = names(dir.path())
        .into_iter()
        .filter(|name| name.ends_with(".old"))
        .collect();
    assert_eq!(names(&dir.path().join(&backup[0])), ["old.txt"]);
    assert_eq!(names(dir.path()).len(), 2);
}
