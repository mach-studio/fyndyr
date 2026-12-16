use fyndyr::app::model::*;
use fyndyr::file_systems::entry::*;
use fyndyr::services::rename_target::*;
use fyndyr::ui::favorite::sidebar_item::*;
use fyndyr::ui::shared::info_row::*;
use std::path::{Path, PathBuf};
use std::sync::Once;

/// Returns a window model with its own in-memory database.
fn model() -> Fyndyr {
    static DATA_HOME: Once = Once::new();
    DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
    Fyndyr::default()
}

fn favorite(path: &str) -> FavoriteSidebarItem {
    FavoriteSidebarItem {
        label: "x".into(),
        icon_unicode: 'x',
        entry: FileSystemEntry::new(PathBuf::from(path), None),
    }
}

#[test]
fn test_where_row_for_the_root_folder_does_not_panic() {
    let model = model();
    let _ = format_ancestry(Path::new("/"), &model);
    let _ = format_ancestry(Path::new(""), &model);
    let _ = format_ancestry(Path::new("/home/kenny"), &model);
}

#[test]
fn test_a_path_rename_matches_only_its_path() {
    let target = RenameTarget::Path(PathBuf::from("/a/b"));
    assert!(target.is_path(Path::new("/a/b")));
    assert!(!target.is_path(Path::new("/a/c")));
    assert!(!target.is_favorite(&favorite("/a/b")));
}

#[test]
fn test_a_favorite_rename_matches_only_its_favorite() {
    let target = RenameTarget::FavoriteSidebarItem(favorite("/a/b"));
    assert!(target.is_favorite(&favorite("/a/b")));
    assert!(!target.is_favorite(&favorite("/a/c")));
    assert!(!target.is_path(Path::new("/a/b")));
}
