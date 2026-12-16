//! One bad item doesn't fail a listing, long names still download, a host can't flood Fyndyr with command output,
//! and known_hosts is read and written carefully.
mod common;

use common::FaultyFs;
use fyndyr::file_systems::local::*;
use fyndyr::file_systems::operations::*;
use fyndyr::hosts::known_hosts::*;
use fyndyr::hosts::ssh_connect::*;
use fyndyr::services::file_ops::download_cache::*;
use fyndyr::services::file_ops::execute::*;
use fyndyr::services::file_ops::progress::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn is_root() -> bool {
    // SAFETY: geteuid takes no arguments and always succeeds.
    unsafe { libc::geteuid() == 0 }
}

#[test]
fn test_items_that_cant_be_looked_at_are_left_out_of_a_listing() {
    if is_root() {
        return;
    }
    // Readable but not searchable: names list, but each stat fails
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("locked");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("a"), "").unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o444)).unwrap();

    let listed = FileSystemLocal::new().list_dir(&folder);

    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(listed.unwrap().is_empty());
}

#[test]
fn test_a_listing_still_has_the_good_items() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a"), "").unwrap();
    fs::write(dir.path().join("b"), "").unwrap();

    let listed = FileSystemLocal::new().list_dir(dir.path()).unwrap();

    assert_eq!(listed.len(), 2);
}

#[test]
fn test_a_hidden_sibling_of_a_long_name_fits() {
    let name = "x".repeat(255);
    let sibling = hidden_sibling(&Path::new("/tmp").join(&name), "part");
    let sibling_name = sibling.file_name().unwrap().to_str().unwrap();

    assert!(sibling_name.len() <= 255, "{}", sibling_name.len());
    assert!(sibling_name.starts_with(".xxx"));
    assert!(sibling_name.ends_with(".part"));
}

#[test]
fn test_a_long_name_is_shortened_between_characters() {
    let name = "é".repeat(127);
    let sibling = hidden_sibling(&Path::new("/tmp").join(&name), "old");
    let sibling_name = sibling.file_name().unwrap().to_str().unwrap();
    assert!(sibling_name.len() <= 255);
    assert_eq!(truncate_at_char_boundary("aé", 2), "a");
    assert_eq!(truncate_at_char_boundary("abc", 5), "abc");
}

#[test]
fn test_a_short_name_is_kept_whole() {
    let sibling = hidden_sibling(Path::new("/tmp/report.pdf"), "part");
    let name = sibling.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with(".report.pdf."));
    assert_eq!(name.len(), ".report.pdf.".len() + 32 + ".part".len());
}

#[test]
fn test_a_remote_file_with_a_long_name_opens() {
    let server = tempfile::tempdir().unwrap();
    let name = format!("{}.txt", "n".repeat(240));
    fs::write(server.path().join(&name), "long").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("remote");
    let to = download_cache_path(&cache, "h", &Path::new("/").join(&name)).unwrap();

    let report = run_download(
        &FaultyFs::remote(),
        &server.path().join(&name),
        &cache,
        &to,
        &CancelFlag::new(),
        |_| {},
    );

    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(fs::read_to_string(&to).unwrap(), "long");
}

#[test]
fn test_command_output_is_capped() {
    let mut big: &[u8] = &[b'a'; 2048];
    assert!(read_capped(&mut big, 1024).is_err());

    let mut exact: &[u8] = &[b'a'; 1024];
    assert_eq!(read_capped(&mut exact, 1024).unwrap().len(), 1024);

    let mut odd: &[u8] = b"/home/\xffme\n";
    assert_eq!(read_capped(&mut odd, 1024).unwrap(), "/home/\u{fffd}me\n");
    assert_eq!(MAX_COMMAND_OUTPUT, 1024 * 1024);
}

fn key() -> HostKey {
    HostKey {
        key_type: "ssh-ed25519".into(),
        blob: vec![1, 2, 3, 4],
    }
}

#[test]
fn test_known_hosts_with_a_stray_byte_still_reads() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("known_hosts");
    let mut contents = b"# caf\xe9 server\n".to_vec();
    contents.extend_from_slice(known_hosts_line("example.org", &key()).as_bytes());
    contents.push(b'\n');
    fs::write(&path, contents).unwrap();

    let status = check_known_hosts_file(&path, "example.org", &key()).unwrap();

    assert_eq!(status, KnownHostStatus::Trusted);
    assert_eq!(
        known_key_types_file(&path, "example.org"),
        vec!["ssh-ed25519"]
    );
}

#[test]
fn test_host_names_that_would_break_known_hosts_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("known_hosts");
    for bad in [
        "",
        "a b",
        "a\tb",
        "a\nevil ssh-rsa AAAA",
        "a\u{7}",
        "#x",
        "@revoked",
    ] {
        assert!(!is_valid_known_hosts_name(bad), "{bad:?}");
        assert!(append_known_host(&path, bad, &key()).is_err(), "{bad:?}");
    }
    assert!(!path.exists());
    assert!(is_valid_known_hosts_name("[10.0.0.2]:2222"));
    assert!(is_valid_known_hosts_name("host.example.org"));
}

#[test]
fn test_without_a_home_folder_known_hosts_is_never_relative() {
    let relative = Path::new(".ssh/known_hosts");
    assert!(append_known_host(relative, "example.org", &key()).is_err());
    assert_eq!(
        check_known_hosts_file(relative, "example.org", &key()).unwrap(),
        KnownHostStatus::Unknown
    );
    let options = ConnectOptions::for_user();
    assert!(options.known_hosts.as_os_str().is_empty() || options.known_hosts.is_absolute());
}
