#![cfg(target_os = "linux")]
use fyndyr::utils::trash_item_is_in_home_bin;
use std::path::{Path, PathBuf};

fn item(id: &str) -> trash::TrashItem {
    trash::TrashItem {
        id: id.into(),
        name: "notes".into(),
        original_parent: PathBuf::from("/original"),
        time_deleted: 0,
    }
}

#[test]
fn empty_home_trash_excludes_other_volume_bins() {
    let home = Path::new("/home/user/.local/share/Trash/files");
    assert!(trash_item_is_in_home_bin(
        &item("/home/user/.local/share/Trash/info/notes.trashinfo"),
        home
    ));
    assert!(!trash_item_is_in_home_bin(
        &item("/media/usb/.Trash-1000/info/notes.trashinfo"),
        home
    ));
    assert!(!trash_item_is_in_home_bin(
        &item("/home/user/.local/share/Trash-other/info/notes.trashinfo"),
        home
    ));
    assert!(!trash_item_is_in_home_bin(
        &item("/home/user/.local/share/Trash/info/subdir/notes.trashinfo"),
        home
    ));
    assert!(!trash_item_is_in_home_bin(
        &item("/home/user/.local/share/Trash/info/notes"),
        home
    ));
}
