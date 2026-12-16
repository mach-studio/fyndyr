use crate::hosts::credentials::Credentials;
use crate::hosts::known_hosts::{
    check_known_hosts_file, host_key_preference, known_hosts_name, known_key_types_file,
    type_label, HostKey, KnownHostStatus,
};
use crate::hosts::remote_session::RemoteSession;
use ssh2::Session;
use std::fmt::{self, Display, Formatter};
use std::io::Read;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use uuid::Uuid;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

// Timeout for any one SSH or SFTP request
const SESSION_TIMEOUT: Duration = Duration::from_secs(30);

/// Where trust and keys come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectOptions {
    pub known_hosts: PathBuf,
    // Private keys to try, in order (missing ones are skipped)
    pub key_files: Vec<PathBuf>,
    // Try the keys of a running ssh-agent first
    pub use_agent: bool,
}

impl ConnectOptions {
    /// Returns OpenSSH's defaults: ~/.ssh/known_hosts, ssh-agent, then ~/.ssh/id_ed25519 and ~/.ssh/id_rsa.
    ///
    /// Without an absolute home folder there is no ~/.ssh: no key files are tried, every host is unknown,
    /// and trusting one fails rather than writing .ssh relative to the working directory.
    pub fn for_user() -> Self {
        match user_ssh_dir() {
            Some(ssh) => Self {
                known_hosts: ssh.join("known_hosts"),
                key_files: vec![ssh.join("id_ed25519"), ssh.join("id_rsa")],
                use_agent: true,
            },
            None => Self {
                known_hosts: PathBuf::new(),
                key_files: Vec::new(),
                use_agent: true,
            },
        }
    }
}

/// Returns ~/.ssh, if the home folder is known and absolute.
pub fn user_ssh_dir() -> Option<PathBuf> {
    dirs::home_dir()
        .filter(|home| home.is_absolute())
        .map(|home| home.join(".ssh"))
}

/// A host key that known_hosts doesn't vouch for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnverifiedHostKey {
    // The host as known_hosts names it ("host" or "[host]:port")
    pub name: String,
    pub key: HostKey,
    // Key types already trusted for this host; empty on first connection. If not empty, the host offered a new key type.
    pub known_types: Vec<String>,
}

impl UnverifiedHostKey {
    /// Returns the known types as labels, such as "RSA and ECDSA".
    pub fn known_type_labels(&self) -> String {
        let labels: Vec<String> = self
            .known_types
            .iter()
            .map(|key_type| type_label(key_type))
            .collect();
        match labels.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectError {
    // First connection: the user may trust the key
    UnknownHostKey(UnverifiedHostKey),
    // The host's key differs from the one known: refused
    HostKeyChanged(UnverifiedHostKey),
    // The key was revoked in known_hosts: refused
    HostKeyRevoked(UnverifiedHostKey),
    // Trusted, but no key or correct password was accepted: a password or another user name may still work
    AuthFailed(String),
    Failed(String),
}

impl Display for ConnectError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            ConnectError::UnknownHostKey(host) if !host.known_types.is_empty() => write!(
                f,
                "Warning: {} is known by its {} key, but offered a {} key never seen \
                 from it ({}).",
                host.name,
                host.known_type_labels(),
                host.key.type_label(),
                host.key.fingerprint()
            ),
            ConnectError::UnknownHostKey(host) => write!(
                f,
                "The authenticity of {} can\u{2019}t be established ({} key {}).",
                host.name,
                host.key.type_label(),
                host.key.fingerprint()
            ),
            ConnectError::HostKeyChanged(host) => write!(
                f,
                "Warning: the {} host key of {} has changed (now {}). Someone could be \
                 intercepting the connection, so Fyndyr didn\u{2019}t connect. If the \
                 change is expected, remove the old key from known_hosts \
                 (ssh-keygen -R \"{}\") and connect again.",
                host.key.type_label(),
                host.name,
                host.key.fingerprint(),
                host.name
            ),
            ConnectError::HostKeyRevoked(host) => write!(
                f,
                "The {} host key of {} ({}) is marked as revoked in known_hosts, so \
                 Fyndyr didn\u{2019}t connect.",
                host.key.type_label(),
                host.name,
                host.key.fingerprint()
            ),
            ConnectError::AuthFailed(message) | ConnectError::Failed(message) => {
                f.write_str(message)
            }
        }
    }
}

/// Connects, verifies the host key, logs in and opens SFTP.
pub fn connect(
    ip: &str,
    port: u16,
    credentials: &Credentials,
    options: &ConnectOptions,
) -> Result<RemoteSession, ConnectError> {
    let failed = ConnectError::Failed;
    let tcp = connect_tcp(ip, port).map_err(failed)?;

    let mut sess = Session::new().map_err(|e| failed(format!("Couldn\u{2019}t start SSH: {e}")))?;
    sess.set_timeout(SESSION_TIMEOUT.as_millis() as u32);
    sess.set_tcp_stream(tcp);
    prefer_known_key_types(&sess, ip, port, &options.known_hosts);
    sess.handshake()
        .map_err(|e| failed(format!("The SSH handshake with {ip} failed: {e}")))?;

    verify_host_key(&sess, ip, port, &options.known_hosts)?;

    let method = authenticate(&sess, credentials, options).map_err(ConnectError::AuthFailed)?;
    tracing::info!(
        "logged in to {} as {} with {method}",
        known_hosts_name(ip, port),
        credentials.username
    );

    let sftp = sess
        .sftp()
        .map_err(|e| failed(format!("Couldn\u{2019}t start SFTP: {e}")))?;
    let home_dir = remote_home_dir(&sess).map_err(failed)?;

    Ok(RemoteSession {
        id: Uuid::new_v4(),
        sftp: Arc::new(Mutex::new(sftp)),
        ssh: Arc::new(Mutex::new(sess)),
        home_dir,
    })
}

/// Asks for already-trusted host key types first (see `host_key_preference`).
/// Best effort: the key is still checked after the handshake.
fn prefer_known_key_types(sess: &Session, ip: &str, port: u16, known_hosts: &Path) {
    let known = known_key_types_file(known_hosts, &known_hosts_name(ip, port));
    if known.is_empty() {
        return;
    }
    let Ok(supported) = sess.supported_algs(ssh2::MethodType::HostKey) else {
        return;
    };
    let preference = host_key_preference(&known, &supported).join(",");
    if let Err(e) = sess.method_pref(ssh2::MethodType::HostKey, &preference) {
        tracing::debug!("couldn't prefer the known host key types: {e}");
    }
}

fn verify_host_key(
    sess: &Session,
    ip: &str,
    port: u16,
    known_hosts: &Path,
) -> Result<(), ConnectError> {
    let key = sess
        .host_key()
        .and_then(|(blob, _)| HostKey::from_blob(blob))
        .ok_or_else(|| ConnectError::Failed(format!("{ip} sent no usable host key")))?;
    let name = known_hosts_name(ip, port);
    let status = check_known_hosts_file(known_hosts, &name, &key).map_err(|e| {
        ConnectError::Failed(format!(
            "Couldn\u{2019}t read {}: {e}",
            known_hosts.display()
        ))
    })?;
    let known_types = match &status {
        KnownHostStatus::NewKeyType(types) => types.clone(),
        _ => Vec::new(),
    };
    let host = UnverifiedHostKey {
        name,
        key,
        known_types,
    };
    match status {
        KnownHostStatus::Trusted => Ok(()),
        KnownHostStatus::Unknown | KnownHostStatus::NewKeyType(_) => {
            Err(ConnectError::UnknownHostKey(host))
        }
        KnownHostStatus::Changed => Err(ConnectError::HostKeyChanged(host)),
        KnownHostStatus::Revoked => Err(ConnectError::HostKeyRevoked(host)),
    }
}

/// Tries ssh-agent, then each key file, then the password, and returns what worked.
fn authenticate(
    sess: &Session,
    credentials: &Credentials,
    options: &ConnectOptions,
) -> Result<String, String> {
    let user = credentials.username.as_str();
    // What the server accepts (the query may already log in, for "none")
    let offered = sess
        .auth_methods(user)
        .map(str::to_string)
        .unwrap_or_else(|_| "publickey,password".to_string());
    if sess.authenticated() {
        return Ok("no authentication".to_string());
    }
    let offers = |method: &str| offered.split(',').any(|m| m == method);

    if offers("publickey") {
        if options.use_agent {
            match sess.userauth_agent(user) {
                Ok(()) if sess.authenticated() => return Ok("ssh-agent".to_string()),
                Ok(()) => {}
                Err(e) => tracing::debug!("ssh-agent login didn't work: {e}"),
            }
        }
        for key in options.key_files.iter().filter(|key| key.is_file()) {
            match sess.userauth_pubkey_file(user, None, key, None) {
                Ok(()) if sess.authenticated() => return Ok(key.display().to_string()),
                Ok(()) => {}
                Err(e) => tracing::debug!("{} didn't log in: {e}", key.display()),
            }
        }
    }

    let password = credentials.password.as_deref().unwrap_or("");
    if !password.is_empty() && offers("password") {
        match sess.userauth_password(user, password) {
            Ok(()) if sess.authenticated() => return Ok("a password".to_string()),
            Ok(()) => {}
            Err(e) => tracing::debug!("password login didn't work: {e}"),
        }
    }

    Err(format!(
        "Couldn\u{2019}t log in as \u{201c}{user}\u{201d}: no SSH key was accepted{}.",
        if password.is_empty() {
            " (enter a password to try it too)"
        } else {
            " and the password was refused"
        }
    ))
}

/// Connects to the first address of the host that answers in time.
fn connect_tcp(ip: &str, port: u16) -> Result<TcpStream, String> {
    let addresses = (ip, port)
        .to_socket_addrs()
        .map_err(|e| format!("Couldn\u{2019}t resolve {ip}: {e}"))?;
    let mut last_error = format!("No address found for {ip}");
    for address in addresses {
        match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) {
            Ok(tcp) => return Ok(tcp),
            Err(e) => last_error = format!("Couldn\u{2019}t connect to {address}: {e}"),
        }
    }
    Err(last_error)
}

/// Returns the home folder of the user on the host.
fn remote_home_dir(sess: &Session) -> Result<PathBuf, String> {
    let output = run_command(sess, "echo $HOME")?;
    let home = output.trim();
    if home.is_empty() {
        return Err("The host didn\u{2019}t say where the home folder is".into());
    }
    Ok(PathBuf::from(home))
}

/// Maximum command output kept; `df` and `echo $HOME` print only a few KiB.
pub const MAX_COMMAND_OUTPUT: u64 = 1024 * 1024;

/// Runs a command on the host and returns what it printed, up to `MAX_COMMAND_OUTPUT` bytes.
pub fn run_command(sess: &Session, command: &str) -> Result<String, String> {
    tracing::trace!("ssh command: {:?}", command);
    let mut channel = sess.channel_session().map_err(|e| e.to_string())?;
    channel.exec(command).map_err(|e| e.to_string())?;
    let output = read_capped(&mut channel, MAX_COMMAND_OUTPUT);
    if output.is_ok() {
        let _ = channel.wait_close();
    } else {
        let _ = channel.close();
    }
    output
}

/// Reads all of `reader` as text (invalid UTF-8 replaced), failing if it exceeds `max` bytes.
pub fn read_capped(reader: &mut dyn Read, max: u64) -> Result<String, String> {
    let mut bytes = Vec::new();
    reader
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max {
        return Err(format!("The host sent more than {max} bytes"));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
