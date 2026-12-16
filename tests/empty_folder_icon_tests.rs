use fyndyr::app::{message::Message, model::Fyndyr};
use fyndyr::file_systems::{
    entry::FileSystemEntry,
    local::FileSystemLocal,
    metadata::PathMetadata,
    operations::{FileSystem, FsErrorKind},
};
use fyndyr::message_handlers::folder_icons::{candidates, load, loaded, synchronize};
use fyndyr::ui::path::path_type::PathType;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn entry(path: &Path) -> FileSystemEntry {
    FileSystemEntry::new(
        path.to_path_buf(),
        Some(PathMetadata {
            is_dir: true,
            permissions: 0o755,
            ..Default::default()
        }),
    )
}

fn model(root: &Path, paths: &[PathBuf]) -> Fyndyr {
    Fyndyr {
        active_entry: entry(root),
        file_system_entries: paths.iter().map(|path| entry(path)).collect(),
        path_type: PathType::Icon,
        window_size: iced::Size::new(900.0, 600.0),
        ..Default::default()
    }
}

fn complete(task: iced::Task<Message>, model: &mut Fyndyr) {
    use futures::StreamExt;
    if let Some(mut stream) = iced_runtime::task::into_stream(task) {
        futures::executor::block_on(async {
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(Message::FolderIconsLoaded { epoch, results }) =
                    action
                {
                    let _ = loaded(epoch, results, model);
                }
            }
        });
    }
}

#[test]
fn empty_directory_and_hidden_only_directory_are_distinguished() {
    let temp = tempfile::tempdir().unwrap();
    let fs = FileSystemLocal::new();
    assert!(fs.directory_is_empty(temp.path()).unwrap());
    fs::write(temp.path().join(".hidden"), "data").unwrap();
    assert!(!fs.directory_is_empty(temp.path()).unwrap());
}

#[test]
fn missing_and_regular_file_are_errors_not_empty() {
    let temp = tempfile::tempdir().unwrap();
    let fs = FileSystemLocal::new();
    assert_eq!(
        fs.directory_is_empty(&temp.path().join("absent"))
            .unwrap_err()
            .kind,
        FsErrorKind::NotFound
    );
    let file = temp.path().join("file");
    fs::write(&file, "data").unwrap();
    assert_eq!(
        fs.directory_is_empty(&file).unwrap_err().kind,
        FsErrorKind::NotADirectory
    );
}

#[test]
fn directory_links_are_not_probed() {
    let temp = tempfile::tempdir().unwrap();
    let link = temp.path().join("link");
    std::os::unix::fs::symlink(temp.path(), &link).unwrap();
    assert!(FileSystemLocal::new().directory_is_empty(&link).is_err());
    let mut m = model(temp.path(), &[]);
    m.file_system_entries.push(FileSystemEntry::from_local(
        link.clone(),
        fs::symlink_metadata(&link).unwrap(),
    ));
    assert!(candidates(&m).is_empty());
}

#[test]
fn background_results_populate_both_empty_and_full_icons() {
    let temp = tempfile::tempdir().unwrap();
    let empty = temp.path().join("empty");
    let full = temp.path().join("full");
    fs::create_dir(&empty).unwrap();
    fs::create_dir(&full).unwrap();
    fs::write(full.join(".hidden"), "data").unwrap();
    let mut m = model(temp.path(), &[empty.clone(), full.clone()]);
    let task = load(&mut m);
    complete(task, &mut m);
    assert!(m.folder_is_known_empty(&empty));
    assert!(!m.folder_is_known_empty(&full));
    assert_eq!(
        m.folder_emptiness.get(&(m.file_system.id(), full)),
        Some(&false)
    );
    assert!(iced_runtime::task::into_stream(load(&mut m)).is_none());
}

#[test]
fn refresh_rechecks_a_folder_after_contents_change() {
    let temp = tempfile::tempdir().unwrap();
    let child = temp.path().join("child");
    fs::create_dir(&child).unwrap();
    let mut m = model(temp.path(), std::slice::from_ref(&child));
    let task = load(&mut m);
    complete(task, &mut m);
    assert!(m.folder_is_known_empty(&child));
    fs::write(child.join("new"), "data").unwrap();
    m.folder_load.advance();
    synchronize(&mut m);
    let task = load(&mut m);
    complete(task, &mut m);
    assert!(!m.folder_is_known_empty(&child));
}

#[test]
fn old_completion_cannot_replace_state_after_navigation() {
    let temp = tempfile::tempdir().unwrap();
    let child = temp.path().join("child");
    fs::create_dir(&child).unwrap();
    let mut m = model(temp.path(), std::slice::from_ref(&child));
    let old = load(&mut m);
    m.folder_load.advance();
    synchronize(&mut m);
    complete(old, &mut m);
    assert!(!m.folder_is_known_empty(&child));
    let task = load(&mut m);
    complete(task, &mut m);
    assert!(m.folder_is_known_empty(&child));
}

#[test]
fn ten_thousand_folders_only_probe_the_built_grid_range() {
    let root = Path::new("/synthetic");
    let paths: Vec<PathBuf> = (0..10_000)
        .map(|i| root.join(format!("folder-{i:05}")))
        .collect();
    let mut m = model(root, &paths);
    let first = candidates(&m);
    assert!(!first.is_empty());
    assert!(first.len() < 500);
    m.icon_scroll.scroll_y = 20_000.0;
    let later = candidates(&m);
    assert!(!later.is_empty());
    assert!(later.len() < 500);
    assert!(later.iter().all(|path| !first.contains(path)));
}

#[test]
fn failed_probes_stay_unknown_and_are_not_retried_until_refresh() {
    let temp = tempfile::tempdir().unwrap();
    let missing = temp.path().join("gone");
    let mut m = model(temp.path(), std::slice::from_ref(&missing));
    let task = load(&mut m);
    complete(task, &mut m);
    assert!(!m.folder_is_known_empty(&missing));
    assert!(!m
        .folder_emptiness
        .contains_key(&(m.file_system.id(), missing)));
    assert!(iced_runtime::task::into_stream(load(&mut m)).is_none());
}
