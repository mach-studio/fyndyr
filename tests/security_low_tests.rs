// Low findings of the security review: set-ID bits, umask, link swaps during deletion,
// new host key types, passwords in Debug output, and macOS quarantine.
mod common;

use common::FaultyFs;
use fyndyr::app::message::*;
use fyndyr::file_systems::local::*;
use fyndyr::file_systems::operations::*;
use fyndyr::hosts::credentials::*;
use fyndyr::hosts::host::*;
use fyndyr::hosts::known_hosts::*;
use fyndyr::hosts::login_dialog_state::*;
use fyndyr::hosts::ssh_connect::*;
use fyndyr::services::file_ops::download_cache::*;
use fyndyr::services::file_ops::execute::*;
use fyndyr::services::file_ops::plan::*;
use fyndyr::services::file_ops::progress::*;
use fyndyr::ui::confirm_dialog::state::*;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};

fn mode(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
}

/// Returns this process's umask without changing it.
fn umask() -> Option<u32> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|line| line.starts_with("Umask:"))?;
    u32::from_str_radix(line.trim_start_matches("Umask:").trim(), 8).ok()
}

fn source(path: &Path) -> TransferSource {
    TransferSource {
        path: path.to_path_buf(),
        is_dir: path.is_dir(),
    }
}

#[test]
fn test_a_copy_drops_setuid_setgid_and_sticky() {
    let dir = tempfile::tempdir().unwrap();
    let tool = dir.path().join("tool");
    fs::write(&tool, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o7755)).unwrap();
    assert_eq!(mode(&tool) & 0o6000, 0o6000, "set-ID bits on the original");
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();

    let report = transfer(
        &FileSystemLocal::new(),
        &[source(&tool)],
        Transfer::CopyInto(&dest),
    );
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let copy = dest.join("tool");
    assert_eq!(
        mode(&copy) & 0o7000,
        0,
        "no set-ID or sticky bit on the copy"
    );

    assert_eq!(mode(&copy) & 0o700, 0o700);

    assert_eq!(mode(&tool), 0o7755);
}

#[test]
fn test_create_writer_drops_set_id_bits() {
    let dir = tempfile::tempdir().unwrap();
    let local = FileSystemLocal::new();
    let made = dir.path().join("made");
    drop(local.create_writer(&made, 0o4755).unwrap());
    assert_eq!(mode(&made) & 0o7000, 0);
}

#[test]
fn test_a_copy_is_lowered_by_the_umask() {
    let Some(umask) = umask() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let open = dir.path().join("open");
    fs::write(&open, "x").unwrap();
    fs::set_permissions(&open, fs::Permissions::from_mode(0o777)).unwrap();
    let dest = dir.path().join("dest");
    fs::create_dir(&dest).unwrap();

    let report = transfer(
        &FileSystemLocal::new(),
        &[source(&open)],
        Transfer::CopyInto(&dest),
    );
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(mode(&dest.join("open")), 0o777 & !umask);
}

#[test]
fn test_copied_mode_keeps_only_rwx() {
    assert_eq!(copied_mode(0o104755), 0o755);
    assert_eq!(copied_mode(0o2644), 0o644);
    assert_eq!(copied_mode(0o1777), 0o777);
    assert_eq!(copied_mode(0o600), 0o600);
}

/// Returns a shared folder with `tree/sub/{a,b}` to delete, and a victim folder whose files must survive.
fn race_setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("shared/tree");
    fs::create_dir_all(tree.join("sub")).unwrap();
    fs::write(tree.join("sub/a"), "a").unwrap();
    fs::write(tree.join("sub/b"), "b").unwrap();
    let victim = dir.path().join("home");
    fs::create_dir(&victim).unwrap();
    fs::write(victim.join("a"), "keep me").unwrap();
    fs::write(victim.join("b"), "keep me too").unwrap();
    (dir, tree, victim)
}

/// While `tree/sub` is being emptied, swaps it for a link to `victim`, as another writer in the shared folder could.
fn swap_in_link(tree: &Path, victim: &Path, moved: &Path) {
    fs::rename(tree.join("sub"), moved).unwrap();
    symlink(victim, tree.join("sub")).unwrap();
}

#[test]
fn test_a_folder_swapped_for_a_link_mid_delete_deletes_nothing_outside() {
    let (dir, tree, victim) = race_setup();
    let moved = dir.path().join("shared/moved-away");
    let mut swapped = false;
    let result = FileSystemLocal::new().remove_tree(&tree, &mut |step| {
        if let RemoveStep::Starting(path) = step {
            if path.parent() == Some(&tree.join("sub")) && !swapped {
                swapped = true;
                swap_in_link(&tree, &victim, &moved);
            }
        }
        Ok(())
    });
    assert!(swapped);

    assert_eq!(fs::read_to_string(victim.join("a")).unwrap(), "keep me");
    assert_eq!(fs::read_to_string(victim.join("b")).unwrap(), "keep me too");
    // What was deleted is what was opened: the real `sub`, wherever it went
    assert!(!moved.join("a").exists() && !moved.join("b").exists());
    // The link in its place isn't removed; that is reported
    assert!(result.is_err(), "{result:?}");
    assert!(fs::symlink_metadata(tree.join("sub")).unwrap().is_symlink());
}

#[test]
fn test_a_folder_swapped_for_a_link_before_it_is_opened_removes_only_the_link() {
    let (_dir, tree, victim) = race_setup();

    fs::remove_dir_all(tree.join("sub")).unwrap();
    symlink(&victim, tree.join("sub")).unwrap();
    FileSystemLocal::new()
        .remove_tree(&tree, &mut |_| Ok(()))
        .unwrap();
    assert!(!tree.exists());
    assert_eq!(fs::read_to_string(victim.join("a")).unwrap(), "keep me");
}

#[test]
fn test_run_delete_reports_each_item_and_follows_no_link() {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("precious"), "x").unwrap();
    let tree = dir.path().join("tree");
    fs::create_dir_all(tree.join("a/b")).unwrap();
    fs::write(tree.join("a/b/f"), "f").unwrap();
    fs::write(tree.join("g"), "g").unwrap();
    symlink(&outside, tree.join("link")).unwrap();
    symlink("/nonexistent", tree.join("broken")).unwrap();

    let mut last = JobProgress::default();
    let report = run_delete(
        &FileSystemLocal::new(),
        std::slice::from_ref(&tree),
        &CancelFlag::new(),
        |progress| last = progress.clone(),
    );
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(!tree.exists());
    assert!(outside.join("precious").exists());

    assert_eq!(last.items_done, 7);
    assert_eq!(last.items_total, 7);
}

#[test]
fn test_cancelling_a_delete_stops_before_the_next_item() {
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("tree");
    fs::create_dir(&tree).unwrap();
    for name in ["1", "2", "3"] {
        fs::write(tree.join(name), name).unwrap();
    }
    let mut removed = 0;
    let result = FileSystemLocal::new().remove_tree(&tree, &mut |step| match step {
        RemoveStep::Starting(path) if removed == 1 => Err(FsError::cancelled(path)),
        RemoveStep::Removed(_) => {
            removed += 1;
            Ok(())
        }
        _ => Ok(()),
    });
    assert_eq!(result.unwrap_err().kind, FsErrorKind::Cancelled);
    assert_eq!(fs::read_dir(&tree).unwrap().count(), 2);
}

#[test]
fn test_deleting_a_missing_item_or_a_file_works_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let local = FileSystemLocal::new();
    local
        .remove_tree(&dir.path().join("nothing"), &mut |_| Ok(()))
        .unwrap();
    let file = dir.path().join("file");
    fs::write(&file, "x").unwrap();
    remove_tree(&local, &file).unwrap();
    assert!(!file.exists());

    let folder = dir.path().join("folder");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("inside"), "x").unwrap();
    symlink(&folder, dir.path().join("link")).unwrap();
    remove_tree(&local, &dir.path().join("link")).unwrap();
    assert!(folder.join("inside").exists());
}

#[test]
fn test_the_path_walk_still_serves_other_file_systems() {
    // FaultyFs (like SFTP) has no handle-based walk, so the trait's default is used
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("tree");
    fs::create_dir_all(tree.join("x/y")).unwrap();
    fs::write(tree.join("x/y/z"), "z").unwrap();
    remove_tree(&FaultyFs::remote(), &tree).unwrap();
    assert!(!tree.exists());
}

const ED25519: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIPdZ4VDiuVqJwpA6kvUDspONwIjXKg6v79kqAabLkFKC";

fn ed25519() -> HostKey {
    HostKey::from_blob(&base64_decode(ED25519).unwrap()).unwrap()
}

#[test]
fn test_every_other_known_type_is_listed_once() {
    let text = "\
10.0.0.5 ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQ
10.0.0.5,nas.lan ecdsa-sha2-nistp256 AAAAE2VjZHNh
10.0.0.5 ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAg
@cert-authority 10.0.0.5 ssh-dss AAAAB3NzaC1kc3M
10.0.0.9 ssh-dss AAAAB3NzaC1kc3M
";
    assert_eq!(
        check_known_hosts(text, "10.0.0.5", &ed25519()),
        KnownHostStatus::NewKeyType(vec![
            "ssh-rsa".to_string(),
            "ecdsa-sha2-nistp256".to_string()
        ])
    );
    assert_eq!(
        known_key_types(text, "10.0.0.5"),
        ["ssh-rsa", "ecdsa-sha2-nistp256"]
    );
    assert_eq!(known_key_types(text, "10.0.0.7"), Vec::<String>::new());

    assert_eq!(
        check_known_hosts(text, "10.0.0.7", &ed25519()),
        KnownHostStatus::Unknown
    );
}

#[test]
fn test_known_types_are_asked_for_first_like_openssh() {
    let supported = [
        "ssh-ed25519",
        "ecdsa-sha2-nistp256",
        "rsa-sha2-512",
        "rsa-sha2-256",
        "ssh-rsa",
    ];
    assert_eq!(
        host_key_preference(&["ssh-rsa".to_string()], &supported),
        [
            "rsa-sha2-512",
            "rsa-sha2-256",
            "ssh-rsa",
            "ssh-ed25519",
            "ecdsa-sha2-nistp256"
        ]
    );
    assert_eq!(
        host_key_preference(&["ecdsa-sha2-nistp256".to_string()], &supported)[0],
        "ecdsa-sha2-nistp256"
    );

    assert_eq!(host_key_preference(&[], &supported), supported);
}

fn new_type(name: &str) -> UnverifiedHostKey {
    UnverifiedHostKey {
        name: name.to_string(),
        key: ed25519(),
        known_types: vec!["ssh-rsa".to_string(), "ecdsa-sha2-nistp256".to_string()],
    }
}

#[test]
fn test_a_new_key_type_gets_a_warning_not_the_first_use_question() {
    let dialog = ConfirmDialog::trust_host_key("nas", new_type("10.0.0.5"));
    assert!(dialog.title.starts_with("Warning"), "{}", dialog.title);
    assert!(
        dialog.message.contains("RSA and ECDSA"),
        "{}",
        dialog.message
    );
    assert!(dialog.message.contains("ED25519"));
    assert!(dialog.message.contains(&ed25519().fingerprint()));
    assert!(dialog.message.contains("intercepting"));
    assert!(!dialog.message.contains("hasn\u{2019}t connected"));
    assert!(dialog.destructive);
    assert_eq!(dialog.confirm_label, "Trust New Key and Connect");

    match dialog.accept() {
        ConfirmAction::TrustHostKey(host) => assert_eq!(host, new_type("10.0.0.5")),
        other => panic!("{other:?}"),
    }
    let message = ConnectError::UnknownHostKey(new_type("10.0.0.5")).to_string();
    assert!(message.starts_with("Warning: 10.0.0.5 is known by its RSA and ECDSA key"));
}

const PASSWORD: &str = "hunter2-Secret!";

#[test]
fn test_credentials_debug_hides_the_password() {
    let credentials = Credentials {
        username: "kenny".into(),
        password: Some(PASSWORD.into()),
    };
    for text in [format!("{credentials:?}"), format!("{credentials:#?}")] {
        assert!(!text.contains(PASSWORD), "{text}");
        assert!(
            text.contains("kenny") && text.contains("<redacted>"),
            "{text}"
        );
    }
    let none = Credentials::default();
    assert!(format!("{none:?}").contains("password: None"));
}

#[test]
fn test_the_login_dialog_and_typing_messages_hide_the_password() {
    let dialog = LoginDialogState {
        host: Host::default(),
        username: "kenny".into(),
        password: PASSWORD.to_string().into(),
        error_message: None,
        keys_rejected: false,
    };
    let text = format!("{dialog:#?}");
    assert!(!text.contains(PASSWORD), "{text}");
    assert!(text.contains("<redacted>"));

    assert!(format!("{:?}", LoginDialogState::default()).contains("password: \"\""));

    let message = Message::UpdateLoginPassword {
        password: Secret(PASSWORD.into()),
    };
    let text = format!("{message:?}");
    assert!(!text.contains(PASSWORD), "{text}");
    assert!(text.contains("UpdateLoginPassword"));
    assert_eq!(Secret(PASSWORD.into()).into_inner(), PASSWORD);
}

#[test]
fn test_quarantining_a_download_is_harmless_where_there_is_none() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("f");
    fs::write(&file, "x").unwrap();
    quarantine_download(&file).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "x");
}

#[cfg(target_os = "macos")]
#[test]
fn test_downloads_to_open_are_quarantined_on_macos() {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let quarantine = |path: &Path| -> Option<String> {
        let c_path = CString::new(path.as_os_str().as_bytes()).unwrap();
        let mut buffer = [0u8; 256];
        // SAFETY: `c_path` and the attribute name are valid NUL-terminated C strings that outlive the call;
        // `buffer` is a live, writable buffer and its exact length is passed.
        let size = unsafe {
            libc::getxattr(
                c_path.as_ptr(),
                c"com.apple.quarantine".as_ptr(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                0,
                libc::XATTR_NOFOLLOW,
            )
        };
        (size > 0).then(|| String::from_utf8_lossy(&buffer[..size as usize]).into_owned())
    };
    let server = tempfile::tempdir().unwrap();
    fs::create_dir_all(server.path().join("App.app/Contents")).unwrap();
    fs::write(server.path().join("App.app/Contents/run"), "#!/bin/sh\n").unwrap();
    let cache = tempfile::tempdir().unwrap();
    let to = download_cache_path(cache.path(), "nas", Path::new("/App.app")).unwrap();
    let report = run_download(
        &FaultyFs::remote(),
        &server.path().join("App.app"),
        cache.path(),
        &to,
        &CancelFlag::new(),
        |_| {},
    );
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    for path in [to.clone(), to.join("Contents"), to.join("Contents/run")] {
        let value = quarantine(&path).unwrap_or_default();
        assert!(
            value.starts_with("0081;") && value.contains(";Fyndyr;"),
            "{value}"
        );
    }
}
