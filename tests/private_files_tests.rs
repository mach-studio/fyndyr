//! Fyndyr's private files can't be read by other users: the download cache and data folder are 0700,
//! fyndyr.db and known_hosts 0600. Downloads to open are never executable.
mod common;

use common::FaultyFs;
use fyndyr::hosts::known_hosts::*;
use fyndyr::services::file_ops::download_cache::*;
use fyndyr::services::file_ops::execute::*;
use fyndyr::services::file_ops::progress::*;
use fyndyr::services::persistence::database::schema::*;
use fyndyr::services::private_files::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn mode(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
}

/// Returns whether names in `dir` ignore case, as by default on macOS.
fn names_ignore_case(dir: &Path) -> bool {
    let probe = dir.join("case-probe");
    fs::write(&probe, "").unwrap();
    let ignored = dir.join("CASE-PROBE").exists();
    fs::remove_file(&probe).unwrap();
    ignored
}

#[test]
fn test_the_download_cache_is_private() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("fyndyr/remote");
    let to = download_cache_path(&cache, "host:22", Path::new("/srv/a.txt")).unwrap();

    prepare_download_folder(&cache, &to).unwrap();

    assert_eq!(mode(&cache), 0o700);
    assert_eq!(mode(&dir.path().join("fyndyr")), 0o700);
    assert_eq!(mode(&cache.join("host_22")), 0o700);
    assert_eq!(mode(to.parent().unwrap()), 0o700);
}

#[test]
fn test_an_existing_open_download_cache_is_tightened() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("remote");
    fs::create_dir(&cache).unwrap();
    fs::set_permissions(&cache, fs::Permissions::from_mode(0o755)).unwrap();
    let to = download_cache_path(&cache, "h", Path::new("/a")).unwrap();

    prepare_download_folder(&cache, &to).unwrap();

    assert_eq!(mode(&cache), 0o700);
}

#[test]
fn test_the_cache_root_is_lowercase() {
    let root = download_cache_root().unwrap();
    assert!(root.ends_with("fyndyr/remote"), "{}", root.display());
}

#[test]
fn test_a_downloaded_program_is_not_executable() {
    let server = tempfile::tempdir().unwrap();
    let tool = server.path().join("tool.sh");
    fs::write(&tool, "#!/bin/sh\necho hi\n").unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("remote");
    let to = download_cache_path(&cache, "h", Path::new("/tool.sh")).unwrap();

    let report = run_download(
        &FaultyFs::remote(),
        &tool,
        &cache,
        &to,
        &CancelFlag::new(),
        |_| {},
    );

    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(mode(&to) & 0o111, 0, "mode {:o}", mode(&to));
    assert_eq!(fs::read_to_string(&to).unwrap(), "#!/bin/sh\necho hi\n");
}

#[test]
fn test_the_database_and_its_folder_are_private() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("fyndyr");
    let db = data.join("fyndyr.db");

    Schema::open(&db).unwrap();

    assert_eq!(mode(&data), 0o700);
    assert_eq!(mode(&db), 0o600);
}

#[test]
fn test_an_existing_readable_database_is_tightened() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("fyndyr.db");
    Schema::open(&db).unwrap();
    fs::set_permissions(&db, fs::Permissions::from_mode(0o644)).unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();

    Schema::open(&db).unwrap();

    assert_eq!(mode(&db), 0o600);
    assert_eq!(mode(dir.path()), 0o700);
}

#[test]
fn test_a_new_known_hosts_and_ssh_folder_are_private() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join(".ssh/known_hosts");
    let key = HostKey {
        key_type: "ssh-ed25519".into(),
        blob: vec![1, 2, 3],
    };

    append_known_host(&path, "example.org", &key).unwrap();

    assert_eq!(mode(&home.path().join(".ssh")), 0o700);
    assert_eq!(mode(&path), 0o600);
}

#[test]
fn test_an_existing_ssh_folder_is_left_as_it_is() {
    let home = tempfile::tempdir().unwrap();
    let ssh = home.path().join(".ssh");
    fs::create_dir(&ssh).unwrap();
    fs::set_permissions(&ssh, fs::Permissions::from_mode(0o750)).unwrap();
    let key = HostKey {
        key_type: "ssh-ed25519".into(),
        blob: vec![1, 2, 3],
    };

    append_known_host(&ssh.join("known_hosts"), "example.org", &key).unwrap();

    assert_eq!(mode(&ssh), 0o750);
    assert_eq!(mode(&ssh.join("known_hosts")), 0o600);
}

#[test]
fn test_the_old_capitalised_cache_is_removed() {
    let cache_dir = tempfile::tempdir().unwrap();
    let old = cache_dir.path().join("Fyndyr/remote/h/0123456789abcdef");
    fs::create_dir_all(&old).unwrap();
    fs::write(old.join("a.txt"), "copy").unwrap();

    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("keep"), "keep").unwrap();
    std::os::unix::fs::symlink(outside.path(), cache_dir.path().join("Fyndyr/link")).unwrap();

    if names_ignore_case(cache_dir.path()) {
        // On case-insensitive systems, "Fyndyr" is the new "fyndyr" folder, so it's kept
        assert!(!remove_old_download_cache(cache_dir.path()).unwrap());
        assert!(old.join("a.txt").exists());
        assert!(outside.path().join("keep").exists());
        return;
    }

    assert!(remove_old_download_cache(cache_dir.path()).unwrap());

    assert!(!cache_dir.path().join("Fyndyr").exists());
    assert!(outside.path().join("keep").exists());

    assert!(!remove_old_download_cache(cache_dir.path()).unwrap());
}

#[test]
fn test_the_new_cache_is_never_removed_as_the_old_one() {
    let cache_dir = tempfile::tempdir().unwrap();
    let new = cache_dir.path().join("fyndyr/remote");
    fs::create_dir_all(&new).unwrap();
    fs::write(new.join("kept"), "x").unwrap();
    // Where names ignore case, "Fyndyr" is the same folder; elsewhere a link stands in, and a link is never the old cache
    if !names_ignore_case(cache_dir.path()) {
        std::os::unix::fs::symlink("fyndyr", cache_dir.path().join("Fyndyr")).unwrap();
    }

    assert!(!remove_old_download_cache(cache_dir.path()).unwrap());
    assert!(new.join("kept").exists());
}

#[test]
fn test_private_helpers_leave_links_alone() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    fs::write(&target, "").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o644)).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();

    make_file_private(&link).unwrap();

    assert_eq!(mode(&target), 0o644);
}
