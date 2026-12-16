//! Linux portability: the XDG Trash, Trash folders hidden only where a volume keeps them, and no panics without a home folder.
use fyndyr::file_systems::local::*;
use fyndyr::file_systems::operations::*;
use fyndyr::ui::favorite::sidebar_item::*;
use fyndyr::utils::*;
use std::fs;
use std::path::{Path, PathBuf};

#[test]
fn test_the_trash_is_under_the_xdg_data_folder() {
    assert_eq!(
        trash_files_dir(Some(PathBuf::from("/home/me/.data"))),
        PathBuf::from("/home/me/.data/Trash/files")
    );
    assert!(trash_files_dir(None).is_absolute());
    #[cfg(target_os = "linux")]
    assert_eq!(get_os_trash(), trash_files_dir(dirs::data_dir()));
}

#[test]
fn test_a_trash_folder_inside_a_project_is_listed() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join(".Trash")).unwrap();
    fs::create_dir(dir.path().join(".Trash-1000")).unwrap();
    fs::write(dir.path().join("a"), "").unwrap();

    let names: Vec<String> = FileSystemLocal::new()
        .list_dir(dir.path())
        .unwrap()
        .iter()
        .map(|e| e.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();

    assert_eq!(names.len(), 3, "{names:?}");
}

#[test]
fn test_trash_folders_at_a_volume_root_are_hidden() {
    let root = Path::new("/");
    assert!(is_volume_root(root));
    assert!(is_volume_trash(root, Path::new("/.Trash-1000")));
    assert!(is_volume_trash(root, Path::new("/.Trash")));
    assert!(is_volume_trash(root, Path::new("/.Trashes")));
    assert!(!is_volume_trash(root, Path::new("/.Trash-")));
    assert!(!is_volume_trash(root, Path::new("/.Trash-x")));
    assert!(!is_volume_trash(root, Path::new("/home")));
}

#[test]
fn test_an_ordinary_folder_is_not_a_volume_root() {
    let dir = tempfile::tempdir().unwrap();
    let inner = dir.path().join("inner");
    fs::create_dir(&inner).unwrap();
    assert!(!is_volume_root(&inner));
    assert!(!is_volume_trash(&inner, &inner.join(".Trash")));
}

#[test]
fn test_home_or_root_is_absolute() {
    assert!(home_or_root().is_absolute());
}

#[test]
fn test_the_default_home_favorite_does_not_panic() {
    let item = FavoriteSidebarItem::default();
    assert!(item.entry.path.is_absolute());
}
