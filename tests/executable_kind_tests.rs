use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::file_systems::kind::Kind;
use fyndyr::file_systems::local::FileSystemLocal;
use fyndyr::file_systems::metadata::PathMetadata;
use fyndyr::file_systems::operations::FileSystem;
use fyndyr::ui::icons::Icon;
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const ELF: &[u8] = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x02\0>\0";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

fn write(dir: &Path, name: &str, contents: &[u8], mode: u32) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, contents).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
    path
}

/// Returns each listed item's Kind, by name.
fn listed_kinds(dir: &Path) -> HashMap<String, Kind> {
    FileSystemLocal
        .list_dir(dir)
        .unwrap()
        .into_iter()
        .map(|entry| (entry.name().into_owned(), entry.kind()))
        .collect()
}

#[test]
fn listings_tell_runnable_files_by_mode_and_contents() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    write(dir, "tool", ELF, 0o755);
    write(dir, "build.sh", b"#!/bin/bash\nmake\n", 0o755);
    write(dir, "notes", b"plain text\n", 0o755);
    write(dir, "photo.png", PNG, 0o755);
    write(dir, "object", ELF, 0o644);
    write(dir, "Tool.AppImage", ELF, 0o644);
    write(
        dir,
        "tool.desktop",
        b"[Desktop Entry]\nType=Application\nExec=tool\n",
        0o644,
    );
    write(dir, "link.desktop", b"[Desktop Entry]\nType=Link\n", 0o644);
    std::os::unix::fs::symlink(dir.join("tool"), dir.join("alias")).unwrap();
    fs::create_dir(dir.join("bin")).unwrap();

    let kinds = listed_kinds(dir);
    assert_eq!(kinds["tool"], Kind::Application);
    assert_eq!(kinds["build.sh"], Kind::Script);
    assert_eq!(kinds["notes"], Kind::File);
    assert_eq!(kinds["photo.png"], Kind::Image);
    assert_eq!(kinds["object"], Kind::File);
    assert_eq!(kinds["Tool.AppImage"], Kind::Application);
    assert_eq!(kinds["tool.desktop"], Kind::Application);
    assert_eq!(kinds["link.desktop"], Kind::Other("desktop".into()));
    assert_eq!(kinds["alias"], Kind::Application);
    assert_eq!(kinds["bin"], Kind::Folder);
}

#[test]
fn a_link_to_an_executable_stays_a_link() {
    let dir = tempfile::tempdir().unwrap();
    let tool = write(dir.path(), "tool", ELF, 0o755);
    let alias = dir.path().join("alias");
    std::os::unix::fs::symlink(&tool, &alias).unwrap();

    let entry = FileSystemEntry::from_local(alias.clone(), fs::symlink_metadata(&alias).unwrap());
    assert!(entry.is_symlink());
    assert_eq!(entry.kind(), Kind::Application);
}

#[test]
fn runnable_kinds_show_the_source_icon() {
    assert_eq!(Kind::Application.icon(), Icon::Application);
    assert_eq!(Kind::Script.icon(), Icon::Source);
    assert_eq!(Kind::Script.to_string(), "Script");

    assert!(!Kind::Script.is_ascii());
}

#[test]
fn entries_without_a_look_inside_keep_the_extension_kind() {
    // Remote listings never read contents: an execute bit alone doesn't make an application
    let metadata = PathMetadata {
        permissions: 0o100755,
        ..PathMetadata::default()
    };
    let entry = FileSystemEntry::new(PathBuf::from("/srv/run.sh"), Some(metadata));
    assert_eq!(entry.kind(), Kind::Source);
    let entry = FileSystemEntry::new(PathBuf::from("/srv/tool"), None);
    assert_eq!(entry.kind(), Kind::File);
}
