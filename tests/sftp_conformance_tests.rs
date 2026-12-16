// FileSystem conformance suite (tests/common) against a real SSH server, plus host-key checks.
// Ignored by default. Start a server with scripts/sftp-test-server.sh, export what it prints, then:
//   cargo test --test sftp_conformance_tests -- --ignored
//
// FYNDYR_SFTP_TEST        user@host[:port] (required; skipped without it)
// FYNDYR_SFTP_KEY         private key (default: ssh-agent, ~/.ssh keys)
// FYNDYR_SFTP_KNOWN_HOSTS known_hosts trusting the server (default ~/.ssh/known_hosts)
// FYNDYR_SFTP_PASSWORD    password, if required
//
// Each test uses its own new folder in the remote home, removed afterwards.
mod common;

use fyndyr::file_systems::local::*;
use fyndyr::file_systems::operations::*;
use fyndyr::file_systems::remote::*;
use fyndyr::hosts::credentials::*;
use fyndyr::hosts::known_hosts::*;
use fyndyr::hosts::remote_session::*;
use fyndyr::hosts::ssh_connect::*;
use fyndyr::services::file_ops::execute::*;
use fyndyr::services::file_ops::plan::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const SKIP: &str = "FYNDYR_SFTP_TEST is not set: skipped (see scripts/sftp-test-server.sh)";

struct Server {
    ip: String,
    port: u16,
    credentials: Credentials,
    options: ConnectOptions,
}

/// Returns the server named by the environment, if any.
fn server() -> Option<Server> {
    let target = std::env::var("FYNDYR_SFTP_TEST").ok()?;
    let (user, address) = target
        .split_once('@')
        .expect("FYNDYR_SFTP_TEST is user@host[:port]");
    let (ip, port) = match address.rsplit_once(':') {
        Some((ip, port)) => (ip, port.parse().expect("a port number")),
        None => (address, 22),
    };
    let mut options = ConnectOptions::for_user();
    if let Ok(key) = std::env::var("FYNDYR_SFTP_KEY") {
        options.key_files = vec![PathBuf::from(key)];
        options.use_agent = false;
    }
    if let Ok(known_hosts) = std::env::var("FYNDYR_SFTP_KNOWN_HOSTS") {
        options.known_hosts = PathBuf::from(known_hosts);
    }
    Some(Server {
        ip: ip.trim_matches(['[', ']']).to_string(),
        port,
        credentials: Credentials {
            username: user.to_string(),
            password: std::env::var("FYNDYR_SFTP_PASSWORD").ok(),
        },
        options,
    })
}

impl Server {
    fn connect(&self) -> Result<RemoteSession, ConnectError> {
        connect(&self.ip, self.port, &self.credentials, &self.options)
    }
}

/// One session shared by every test. A failed login is kept too, so the server isn't retried by every test.
fn session() -> Option<&'static RemoteSession> {
    static SESSION: OnceLock<Option<Result<RemoteSession, String>>> = OnceLock::new();
    let result = SESSION.get_or_init(|| Some(server()?.connect().map_err(|e| e.to_string())));
    match result {
        Some(Ok(session)) => Some(session),
        Some(Err(e)) => panic!("connect: {e}"),
        None => None,
    }
}

/// A new folder in the remote home, removed when dropped.
struct Scratch {
    fs: FileSystemRemote,
    root: PathBuf,
}

impl Scratch {
    fn new(session: &RemoteSession) -> Self {
        let fs = FileSystemRemote::new(session.clone());
        let root = session.home_dir.join(format!(
            "fyndyr-sftp-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs.create_dir(&root).unwrap();
        Self { fs, root }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if let Err(e) = remove_tree(&self.fs, &self.root) {
            eprintln!("couldn't remove {}: {e}", self.root.display());
        }
    }
}

macro_rules! sftp_cases {
    ($($name:ident),* $(,)?) => {
        $(
            #[test]
            #[ignore = "needs an SSH server: see scripts/sftp-test-server.sh"]
            fn $name() {
                let Some(session) = session() else {
                    eprintln!("{SKIP}");
                    return;
                };
                let scratch = Scratch::new(session);
                common::$name(&scratch.fs, &scratch.root);
            }
        )*
    };
}

sftp_cases!(
    create_file_makes_an_empty_file,
    create_file_never_replaces,
    create_dir_never_replaces,
    exists_and_entry_type,
    metadata_of_missing_is_none,
    rename_moves,
    rename_never_overwrites,
    rename_missing_is_not_found,
    read_preview_reads_regular_files_only,
    remove_file_and_empty_dir,
    list_dir_lists_children,
    symlinks_are_links,
    reader_and_writer_round_trip,
    create_writer_never_replaces,
    links_to_folders_are_listed_as_links,
    missing_paths_are_not_found,
    unreadable_file_is_permission_denied,
);

#[test]
fn every_case_is_run_here() {
    // Keep the macro list above in step with common::CASES
    assert_eq!(common::CASES.len(), 17);
}

#[test]
#[ignore = "needs an SSH server: see scripts/sftp-test-server.sh"]
fn folders_copy_between_this_computer_and_the_server() {
    let Some(session) = session() else {
        eprintln!("{SKIP}");
        return;
    };
    let scratch = Scratch::new(session);
    let local_dir = tempfile::tempdir().unwrap();
    let local = FileSystemLocal::new();
    let folder = local_dir.path().join("Photos");
    std::fs::create_dir_all(folder.join("2026")).unwrap();
    std::fs::write(folder.join("2026/a.txt"), "a").unwrap();
    std::os::unix::fs::symlink("2026/a.txt", folder.join("latest")).unwrap();
    let source = |path: &Path| TransferSource {
        path: path.to_path_buf(),
        is_dir: true,
    };

    let up = run_transfer(
        &local,
        &scratch.fs,
        &[source(&folder)],
        Transfer::CopyAcross(&scratch.root),
        &Default::default(),
        |_| {},
    );
    assert!(up.errors.is_empty(), "{:?}", up.errors);
    let remote = scratch.root.join("Photos");
    assert_eq!(common::read(&scratch.fs, &remote.join("2026/a.txt")), "a");
    assert_eq!(
        scratch.fs.read_link(&remote.join("latest")).unwrap(),
        Path::new("2026/a.txt")
    );

    let back = local_dir.path().join("back");
    std::fs::create_dir(&back).unwrap();
    let down = run_transfer(
        &scratch.fs,
        &local,
        &[source(&remote)],
        Transfer::CopyAcross(&back),
        &Default::default(),
        |_| {},
    );
    assert!(down.errors.is_empty(), "{:?}", down.errors);
    assert_eq!(
        std::fs::read_to_string(back.join("Photos/latest")).unwrap(),
        "a"
    );
}

/// Returns a known_hosts file in a temporary folder, with the given text.
fn known_hosts_with(text: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("known_hosts");
    std::fs::write(&path, text).unwrap();
    (dir, path)
}

#[test]
#[ignore = "needs an SSH server: see scripts/sftp-test-server.sh"]
fn unknown_and_changed_host_keys_are_refused_before_logging_in() {
    let Some(mut server) = server() else {
        eprintln!("{SKIP}");
        return;
    };
    let name = known_hosts_name(&server.ip, server.port);

    let (_dir, empty) = known_hosts_with("");
    server.options.known_hosts = empty;
    let unknown = match server.connect() {
        Err(ConnectError::UnknownHostKey(host)) => host,
        other => panic!("expected an unknown key, got {:?}", other.err()),
    };
    assert_eq!(unknown.name, name);
    assert!(unknown.key.fingerprint().starts_with("SHA256:"));

    let (_dir, trusted) = known_hosts_with("# other hosts\nexample.com ssh-ed25519 AAAA\n");
    append_known_host(&trusted, &unknown.name, &unknown.key).unwrap();
    server.options.known_hosts = trusted.clone();
    server.connect().map_err(|e| e.to_string()).unwrap();
    assert!(std::fs::read_to_string(&trusted)
        .unwrap()
        .starts_with("# other hosts\n"));

    if let Ok(output) = std::process::Command::new("ssh-keygen")
        .args(["-l", "-E", "sha256", "-f"])
        .arg(&trusted)
        .output()
    {
        let listed = String::from_utf8_lossy(&output.stdout);
        assert!(
            listed.contains(&unknown.key.fingerprint()),
            "{listed} has no {}",
            unknown.key.fingerprint()
        );
    }

    let mut other = unknown.key.blob.clone();
    let last = other.len() - 1;
    other[last] ^= 0xff;
    let other = HostKey::from_blob(&other).unwrap();
    let (_dir, changed) = known_hosts_with(&format!("{}\n", known_hosts_line(&name, &other)));
    server.options.known_hosts = changed;
    match server.connect() {
        Err(ConnectError::HostKeyChanged(host)) => assert_eq!(host.key, unknown.key),
        other => panic!("expected a changed key, got {:?}", other.err()),
    }
}

#[test]
#[ignore = "needs an SSH server: see scripts/sftp-test-server.sh"]
fn sessions_are_the_same_only_with_the_same_id() {
    let Some(session) = session() else {
        eprintln!("{SKIP}");
        return;
    };
    let same = session.clone();
    let other = RemoteSession {
        id: uuid::Uuid::new_v4(),
        ..session.clone()
    };

    // Comparing a session with itself used to lock its SSH session twice
    assert!(session == session);
    assert_eq!(&same, session);

    assert!(Arc::ptr_eq(&other.ssh, &session.ssh));
    assert_ne!(&other, session);
    assert_eq!(HashSet::from([session.clone(), same, other]).len(), 2);
}

#[test]
#[ignore = "needs an SSH server: see scripts/sftp-test-server.sh"]
fn debug_of_a_session_with_a_poisoned_lock_does_not_panic() {
    let Some(session) = session() else {
        eprintln!("{SKIP}");
        return;
    };
    // Uses its own SSH session, so the shared one isn't poisoned
    let poisoned = RemoteSession {
        ssh: Arc::new(Mutex::new(ssh2::Session::new().unwrap())),
        ..session.clone()
    };
    let ssh = poisoned.ssh.clone();
    let _ = std::thread::spawn(move || {
        let _guard = ssh.lock().unwrap();
        panic!("poisoning the lock on purpose");
    })
    .join();

    assert!(poisoned.ssh.is_poisoned());
    assert!(format!("{poisoned:?}").contains("<poisoned>"));
    assert!(format!("{session:?}").contains("SSH-2.0"));
    assert_eq!(&poisoned, session);
}

#[test]
#[ignore = "needs an SSH server: see scripts/sftp-test-server.sh"]
fn filename_search_finds_files_on_the_server() {
    use fyndyr::services::search::query::*;
    use fyndyr::services::search::remote::*;
    use std::sync::atomic::AtomicBool;

    let Some(session) = session() else {
        eprintln!("{SKIP}");
        return;
    };
    let scratch = Scratch::new(session);
    scratch.fs.create_dir(&scratch.root.join("Beach")).unwrap();
    scratch
        .fs
        .create_dir(&scratch.root.join("Beach/2026"))
        .unwrap();
    scratch
        .fs
        .create_file(&scratch.root.join("Beach/2026/Sunset-BEACH.jpg"))
        .unwrap();
    scratch
        .fs
        .create_file(&scratch.root.join("notes.txt"))
        .unwrap();

    let query = SearchQuery::new(scratch.root.clone(), "beach", SearchMode::Name);
    let mut found = Vec::new();
    let outcome = search_file_system(&scratch.fs, &query, &AtomicBool::new(false), |batch| {
        found.extend(batch.into_iter().map(|entry| entry.path));
        true
    });
    found.sort();
    assert_eq!(
        found,
        [
            scratch.root.join("Beach"),
            scratch.root.join("Beach/2026/Sunset-BEACH.jpg"),
        ]
    );
    assert_eq!(outcome.found, 2);
}
