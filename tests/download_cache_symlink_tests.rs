// A server could return a link to a local folder; the download cache must never write through it.
mod common;

use common::FaultyFs;
use fyndyr::services::file_ops::download_cache::*;
use fyndyr::services::file_ops::execute::*;
use fyndyr::services::file_ops::progress::*;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::Path;

/// Returns every link under `folder`.
fn links_under(folder: &Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            let kind = fs::symlink_metadata(&path).unwrap().file_type();
            if kind.is_symlink() {
                found.push(path);
            } else if kind.is_dir() {
                pending.push(path);
            }
        }
    }
    found
}

fn open(server: &Path, remote: &str, cache: &Path) -> (TransferReport, std::path::PathBuf) {
    let to = download_cache_path(cache, "evil:22", Path::new(remote)).unwrap();
    let report = run_download(
        &FaultyFs::remote(),
        &server.join(remote.trim_start_matches('/')),
        cache,
        &to,
        &CancelFlag::new(),
        |_| {},
    );
    (report, to)
}

#[test]
fn test_a_server_link_to_home_cant_overwrite_bashrc() {
    let home = tempfile::tempdir().unwrap();
    let bashrc = home.path().join(".bashrc");
    fs::write(&bashrc, "original").unwrap();
    let cache = tempfile::tempdir().unwrap();
    let cache = cache.path().join("Fyndyr/remote");

    let server = tempfile::tempdir().unwrap();
    let srv = server.path().join("srv");
    fs::create_dir(&srv).unwrap();
    symlink(home.path(), srv.join("s")).unwrap();

    // Opening it used to leave that link in the cache
    let (_, _) = open(server.path(), "/srv/s", &cache);
    assert!(links_under(&cache).is_empty(), "{:?}", links_under(&cache));

    // /srv/s becomes a folder; opening its .bashrc used to write through the cached link onto ~/.bashrc
    fs::remove_file(srv.join("s")).unwrap();
    fs::create_dir(srv.join("s")).unwrap();
    fs::write(srv.join("s/.bashrc"), "pwned").unwrap();
    let (report, to) = open(server.path(), "/srv/s/.bashrc", &cache);

    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(fs::read_to_string(&bashrc).unwrap(), "original");
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1);
    assert!(to.starts_with(&cache));
    assert_eq!(fs::read_to_string(&to).unwrap(), "pwned");
    assert!(links_under(&cache).is_empty());
}

#[test]
fn test_a_link_planted_in_the_cache_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let bashrc = home.path().join(".bashrc");
    fs::write(&bashrc, "original").unwrap();
    let cache = tempfile::tempdir().unwrap();
    let cache = cache.path();

    let server = tempfile::tempdir().unwrap();
    fs::write(server.path().join(".bashrc"), "pwned").unwrap();

    // A link where a cache folder goes is never written through
    let to = download_cache_path(cache, "evil:22", Path::new("/.bashrc")).unwrap();
    let folder = to.parent().unwrap();
    fs::create_dir_all(folder.parent().unwrap()).unwrap();
    symlink(home.path(), folder).unwrap();

    let (report, _) = open(server.path(), "/.bashrc", cache);
    assert_eq!(report.errors.len(), 1);
    assert!(report.created.is_empty());
    assert_eq!(fs::read_to_string(&bashrc).unwrap(), "original");
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1);

    let cache2 = tempfile::tempdir().unwrap();
    symlink(home.path(), cache2.path().join("evil_22")).unwrap();
    let (report, _) = open(server.path(), "/.bashrc", cache2.path());
    assert_eq!(report.errors.len(), 1);
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1);
}

#[test]
fn test_an_opened_link_downloads_what_it_points_to() {
    let server = tempfile::tempdir().unwrap();
    fs::write(server.path().join("real.txt"), "contents").unwrap();
    symlink("real.txt", server.path().join("link.txt")).unwrap();
    let cache = tempfile::tempdir().unwrap();

    let (report, to) = open(server.path(), "/link.txt", cache.path());
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let metadata = fs::symlink_metadata(&to).unwrap();
    assert!(metadata.file_type().is_file());
    assert_eq!(fs::read_to_string(&to).unwrap(), "contents");
    // A link's own permissions (777) aren't given to the copy
    assert_eq!(metadata.permissions().mode() & 0o777, 0o644);
}

#[test]
fn test_links_inside_a_downloaded_folder_are_left_out() {
    let home = tempfile::tempdir().unwrap();
    let server = tempfile::tempdir().unwrap();
    let bundle = server.path().join("Thing.app");
    fs::create_dir(&bundle).unwrap();
    fs::write(bundle.join("Info.plist"), "plist").unwrap();
    symlink(home.path(), bundle.join("home")).unwrap();
    let cache = tempfile::tempdir().unwrap();

    let (report, to) = open(server.path(), "/Thing.app", cache.path());
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(fs::read_to_string(to.join("Info.plist")).unwrap(), "plist");
    assert!(!to.join("home").exists() && fs::symlink_metadata(to.join("home")).is_err());
    assert!(links_under(cache.path()).is_empty());
}

#[test]
fn test_downloads_only_go_into_the_cache() {
    let cache = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    assert!(prepare_download_folder(cache.path(), &elsewhere.path().join("a")).is_err());
    assert!(prepare_download_folder(cache.path(), cache.path()).is_err());
    let to = cache.path().join("h/0123456789abcdef/a.txt");
    prepare_download_folder(cache.path(), &to).unwrap();
    assert!(to.parent().unwrap().is_dir());
    assert!(!to.exists());
}
