use fyndyr::hosts::credentials::*;
use fyndyr::hosts::known_hosts::*;
use fyndyr::hosts::login_dialog_state::*;
use fyndyr::hosts::ssh_connect::*;
use fyndyr::message_handlers::host::*;
use fyndyr::ui::confirm_dialog::state::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

// Made with ssh-keygen; the fingerprint is what `ssh-keygen -lf` prints
const KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIPdZ4VDiuVqJwpA6kvUDspONwIjXKg6v79kqAabLkFKC";
const KEY_FINGERPRINT: &str = "SHA256:aXloCgE/J+nlZ16UntvuKlrHNeETgcpsGbAiTZH4qdU";
const OTHER_KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIEfXbbp6cK192gp6Ph09Usx8LKT+qQO1iKha/3YlnbO5";
// `ssh-keygen -H` of "[10.0.0.5]:2222" and "10.0.0.6" with KEY
const HASHED: &str = "\
|1|dAjTPwCK+D0whAZTeY5tt9frTqQ=|8cb9PHBBrwU3Y7fhz/kZgkuVLxg= ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPdZ4VDiuVqJwpA6kvUDspONwIjXKg6v79kqAabLkFKC
|1|fn4ckxPhla39A+o3la7ZSXQkrqE=|9kLjg6gvZYKdgytvsSl5vdXsnwo= ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPdZ4VDiuVqJwpA6kvUDspONwIjXKg6v79kqAabLkFKC
";

fn key(encoded: &str) -> HostKey {
    HostKey::from_blob(&base64_decode(encoded).unwrap()).unwrap()
}

fn unverified(name: &str) -> UnverifiedHostKey {
    UnverifiedHostKey {
        name: name.to_string(),
        key: key(KEY),
        known_types: Vec::new(),
    }
}

#[test]
fn test_base64_round_trips() {
    for (bytes, padded) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ] {
        assert_eq!(base64_encode(bytes.as_bytes(), true), padded);
        assert_eq!(
            base64_encode(bytes.as_bytes(), false),
            padded.trim_end_matches('=')
        );
        assert_eq!(base64_decode(padded).unwrap(), bytes.as_bytes());
    }
    assert_eq!(base64_decode("not base64!"), None);
}

#[test]
fn test_host_key_type_and_fingerprint_match_openssh() {
    let key = key(KEY);
    assert_eq!(key.key_type, "ssh-ed25519");
    assert_eq!(key.type_label(), "ED25519");
    assert_eq!(key.fingerprint(), KEY_FINGERPRINT);
    assert_eq!(HostKey::from_blob(b"\0\0"), None);
}

#[test]
fn test_known_hosts_names_add_the_port_unless_22() {
    assert_eq!(known_hosts_name("10.0.0.5", 22), "10.0.0.5");
    assert_eq!(known_hosts_name("10.0.0.5", 2222), "[10.0.0.5]:2222");
}

#[test]
fn test_a_listed_key_is_trusted() {
    let text = format!("# comment\n\nnas,10.0.0.5 ssh-ed25519 {KEY} me@laptop\n");
    assert_eq!(
        check_known_hosts(&text, "10.0.0.5", &key(KEY)),
        KnownHostStatus::Trusted
    );
    assert_eq!(
        check_known_hosts(&text, "NAS", &key(KEY)),
        KnownHostStatus::Trusted
    );
}

#[test]
fn test_hashed_names_are_matched() {
    let trusted = |name| check_known_hosts(HASHED, name, &key(KEY));
    assert_eq!(trusted("[10.0.0.5]:2222"), KnownHostStatus::Trusted);
    assert_eq!(trusted("10.0.0.6"), KnownHostStatus::Trusted);
    assert_eq!(trusted("10.0.0.5"), KnownHostStatus::Unknown);
    assert_eq!(trusted("[10.0.0.6]:2222"), KnownHostStatus::Unknown);
}

#[test]
fn test_another_key_of_the_same_type_is_a_change() {
    let text = format!("10.0.0.5 ssh-ed25519 {KEY}\n");
    assert_eq!(
        check_known_hosts(&text, "10.0.0.5", &key(OTHER_KEY)),
        KnownHostStatus::Changed
    );
    assert_eq!(
        check_known_hosts(HASHED, "10.0.0.6", &key(OTHER_KEY)),
        KnownHostStatus::Changed
    );

    assert_eq!(
        check_known_hosts(&text, "10.0.0.7", &key(OTHER_KEY)),
        KnownHostStatus::Unknown
    );
}

#[test]
fn test_a_key_of_another_type_is_a_new_type_not_changed() {
    // Known by RSA, now offering Ed25519: ask with a warning, like ssh
    let text = "10.0.0.5 ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQ\n";
    assert_eq!(
        check_known_hosts(text, "10.0.0.5", &key(KEY)),
        KnownHostStatus::NewKeyType(vec!["ssh-rsa".to_string()])
    );
}

#[test]
fn test_markers_wildcards_and_negation() {
    let revoked = format!("@revoked * ssh-ed25519 {KEY}\n10.0.0.5 ssh-ed25519 {KEY}\n");
    assert_eq!(
        check_known_hosts(&revoked, "10.0.0.5", &key(KEY)),
        KnownHostStatus::Revoked
    );
    // A certificate authority line doesn't trust the key itself
    let ca = format!("@cert-authority *.lan ssh-ed25519 {KEY}\n");
    assert_eq!(
        check_known_hosts(&ca, "nas.lan", &key(KEY)),
        KnownHostStatus::Unknown
    );
    let wild = format!("10.0.0.?,*.lan,!bad.lan ssh-ed25519 {KEY}\n");
    let check = |name| check_known_hosts(&wild, name, &key(KEY));
    assert_eq!(check("10.0.0.9"), KnownHostStatus::Trusted);
    assert_eq!(check("nas.lan"), KnownHostStatus::Trusted);
    assert_eq!(check("bad.lan"), KnownHostStatus::Unknown);
    assert_eq!(check("10.0.0.10"), KnownHostStatus::Unknown);
}

#[test]
fn test_a_missing_known_hosts_file_knows_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let status = check_known_hosts_file(&dir.path().join("nope"), "h", &key(KEY)).unwrap();
    assert_eq!(status, KnownHostStatus::Unknown);
}

#[test]
fn test_trusting_creates_a_private_known_hosts() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join(".ssh/known_hosts");
    append_known_host(&path, "[10.0.0.5]:2222", &key(KEY)).unwrap();

    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        format!("[10.0.0.5]:2222 ssh-ed25519 {KEY}\n")
    );
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&path), 0o600);
    assert_eq!(mode(path.parent().unwrap()), 0o700);
    assert_eq!(
        check_known_hosts_file(&path, "[10.0.0.5]:2222", &key(KEY)).unwrap(),
        KnownHostStatus::Trusted
    );
}

#[test]
fn test_trusting_keeps_the_other_lines() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("known_hosts");

    fs::write(&path, format!("{}10.0.0.9 ssh-ed25519 {OTHER_KEY}", HASHED)).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    append_known_host(&path, "10.0.0.5", &key(KEY)).unwrap();

    let text = fs::read_to_string(&path).unwrap();
    assert!(text.starts_with(HASHED));
    assert!(text.ends_with(&format!(
        "10.0.0.9 ssh-ed25519 {OTHER_KEY}\n10.0.0.5 ssh-ed25519 {KEY}\n"
    )));

    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o644
    );
}

#[test]
fn test_the_first_use_dialog_shows_the_fingerprint() {
    let dialog = ConfirmDialog::trust_host_key("nas", unverified("[10.0.0.5]:2222"));
    assert_eq!(dialog.title, "Trust \u{201c}nas\u{201d}?");
    assert!(dialog.message.contains("[10.0.0.5]:2222"));
    assert!(dialog.message.contains("ED25519"));
    assert!(dialog.message.contains(KEY_FINGERPRINT));
    assert!(dialog.message.contains("known_hosts"));
    assert_eq!(dialog.confirm_label, "Trust and Connect");
    assert!(!dialog.destructive);
    match dialog.accept() {
        ConfirmAction::TrustHostKey(host) => assert_eq!(host, unverified("[10.0.0.5]:2222")),
        other => panic!("{other:?}"),
    }

    let dialog = ConfirmDialog::trust_host_key("", unverified("10.0.0.5"));
    assert_eq!(dialog.title, "Trust \u{201c}10.0.0.5\u{201d}?");
}

#[test]
fn test_a_changed_key_is_a_clear_refusal() {
    let message = ConnectError::HostKeyChanged(unverified("10.0.0.5")).to_string();
    assert!(message.starts_with("Warning: the ED25519 host key of 10.0.0.5 has changed"));
    assert!(message.contains(KEY_FINGERPRINT));
    assert!(message.contains("didn\u{2019}t connect"));
    assert!(message.contains("ssh-keygen -R \"10.0.0.5\""));
}

#[test]
fn test_unreachable_hosts_fail_without_asking_about_keys() {
    let result = connect(
        "127.0.0.1",
        1,
        &Credentials::default(),
        &ConnectOptions::for_user(),
    );
    match result {
        Err(ConnectError::Failed(message)) => assert!(message.contains("127.0.0.1:1"), "{message}"),
        other => panic!("expected a failure, got {:?}", other.err()),
    }
}

#[test]
fn test_keys_come_first_and_no_password_is_filled_in() {
    let options = ConnectOptions::for_user();
    let ssh = dirs::home_dir().unwrap().join(".ssh");
    assert!(options.use_agent);
    assert_eq!(
        options.key_files,
        vec![ssh.join("id_ed25519"), ssh.join("id_rsa")]
    );
    assert_eq!(options.known_hosts, ssh.join("known_hosts"));
    assert_eq!(LoginDialogState::default().password.as_str(), "");
}

#[test]
fn test_remote_drives_come_from_df_output() {
    let output = "\
Filesystem     1024-blocks  Used Available Capacity Mounted on
/dev/sda1      1000 500 500 50% /
tmpfs          100 0 100 0% /run
/dev/sda2      2000 100 1900 5% /home
/dev/sdb1      3000 0 3000 0% /mnt/My Data
";
    let drives = parse_remote_df_output(output, Path::new("/home/me"));
    let mounts: Vec<&str> = drives.iter().map(|d| d.mount_point.as_str()).collect();
    assert_eq!(mounts, ["/", "/home/me", "/mnt/My Data"]);
    assert_eq!(drives[0].drive_type, "Root");
    assert_eq!(drives[1].drive_type, "Home");
    assert!(!drives[0].is_removable);
    assert!(!drives[1].is_removable);
    assert!(!drives[2].is_removable);
    assert_eq!(drives[0].total_space, 1000 * 1024);
    assert_eq!(drives[0].available_space, 500 * 1024);
}

#[test]
fn test_remote_hotplug_mounts_are_removable() {
    let output = "\
Filesystem     1024-blocks  Used Available Capacity Mounted on
/dev/sda1      1000 500 500 50% /
/dev/sdb1      60000000 1000 59000000 1% /run/media/kenny/USB
/dev/sdc1      8000000 0 8000000 0% /media/kenny/CARD
/dev/disk6s1   500000 0 500000 0% /Volumes/Backup
";
    let drives = parse_remote_df_output(output, Path::new("/home/kenny"));
    assert_eq!(drives.len(), 4);
    assert!(!drives[0].is_removable);
    assert_eq!(drives[0].drive_type, "Root");
    assert!(drives[1].is_removable);
    assert_eq!(drives[1].drive_type, "Removable");
    assert_eq!(drives[1].mount_point, "/run/media/kenny/USB");
    assert!(drives[2].is_removable);
    assert_eq!(drives[2].drive_type, "Removable");
    assert!(drives[3].is_removable);
    assert_eq!(drives[3].drive_type, "Removable");
}
