use crate::services::private_files::{create_private_dir_all, PRIVATE_FILE_MODE};
use openssl::hash::MessageDigest;
use openssl::pkey::PKey;
use openssl::sign::Signer;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// A host's public key, as the server sent it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostKey {
    // "ssh-ed25519", "ssh-rsa", "ecdsa-sha2-nistp256", ...
    pub key_type: String,
    // The key in SSH wire format (what known_hosts stores, in base64)
    pub blob: Vec<u8>,
}

impl HostKey {
    /// Reads the key type from the first field of the blob.
    pub fn from_blob(blob: &[u8]) -> Option<Self> {
        let length = u32::from_be_bytes(blob.get(..4)?.try_into().ok()?) as usize;
        let key_type = std::str::from_utf8(blob.get(4..4 + length)?).ok()?;
        Some(Self {
            key_type: key_type.to_string(),
            blob: blob.to_vec(),
        })
    }

    /// Returns the fingerprint as "SHA256:…", like `ssh-keygen -l`.
    pub fn fingerprint(&self) -> String {
        let digest = openssl::sha::sha256(&self.blob);
        format!("SHA256:{}", base64_encode(&digest, false))
    }

    /// Returns "ED25519", "RSA", "ECDSA", ...
    pub fn type_label(&self) -> String {
        type_label(&self.key_type)
    }
}

/// Returns "ED25519", "RSA", "ECDSA", ... for a key type as known_hosts names it.
pub fn type_label(key_type: &str) -> String {
    let name = key_type.strip_prefix("ssh-").unwrap_or(key_type);
    let name = name.split('-').next().unwrap_or(name);
    name.to_ascii_uppercase()
}

/// What known_hosts says about a host's key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KnownHostStatus {
    // This key is listed for the host
    Trusted,
    // The host isn't listed at all: ask before trusting it
    Unknown,
    // Listed only with keys of other types (named as in known_hosts): a new key type, as after a server
    // upgrade or a man-in-the-middle. Warned about specially (see `ConfirmDialog::trust_host_key`).
    NewKeyType(Vec<String>),
    // The host is listed with a different key of the same type: refuse
    Changed,
    // The key is marked @revoked: refuse
    Revoked,
}

/// Returns the name known_hosts uses: "host" on port 22, "[host]:port" otherwise.
pub fn known_hosts_name(host: &str, port: u16) -> String {
    if port == 22 {
        host.to_string()
    } else {
        format!("[{host}]:{port}")
    }
}

/// Looks up `key` for `name` (see `known_hosts_name`) in a known_hosts file's text.
pub fn check_known_hosts(contents: &str, name: &str, key: &HostKey) -> KnownHostStatus {
    let mut same_type_listed = false;
    let mut other_types: Vec<String> = Vec::new();
    for line in contents.lines() {
        let mut fields = line.split_whitespace();
        let Some(mut first) = fields.next() else {
            continue;
        };
        if first.starts_with('#') {
            continue;
        }
        let marker = first.strip_prefix('@');
        if marker.is_some() {
            match fields.next() {
                Some(patterns) => first = patterns,
                None => continue,
            }
        }
        let (Some(key_type), Some(encoded)) = (fields.next(), fields.next()) else {
            continue;
        };
        if !host_matches(first, name) {
            continue;
        }
        let same_key =
            key_type == key.key_type && base64_decode(encoded).is_some_and(|blob| blob == key.blob);
        match marker {
            Some("revoked") if same_key => return KnownHostStatus::Revoked,
            // @cert-authority and @revoked lines for other keys don't vouch for this key
            Some(_) => {}
            None if same_key => return KnownHostStatus::Trusted,
            None if key_type == key.key_type => same_type_listed = true,
            None => {
                if !other_types.iter().any(|known| known == key_type) {
                    other_types.push(key_type.to_string());
                }
            }
        }
    }
    if same_type_listed {
        KnownHostStatus::Changed
    } else if !other_types.is_empty() {
        KnownHostStatus::NewKeyType(other_types)
    } else {
        KnownHostStatus::Unknown
    }
}

/// Returns the key types trusted for `name`: plain lines only, not @cert-authority or @revoked ones.
pub fn known_key_types(contents: &str, name: &str) -> Vec<String> {
    let mut types: Vec<String> = Vec::new();
    for line in contents.lines() {
        let mut fields = line.split_whitespace();
        let (Some(patterns), Some(key_type)) = (fields.next(), fields.next()) else {
            continue;
        };
        if patterns.starts_with('#') || patterns.starts_with('@') {
            continue;
        }
        if host_matches(patterns, name) && !types.iter().any(|known| known == key_type) {
            types.push(key_type.to_string());
        }
    }
    types
}

/// Returns the host key algorithms to offer, with those already trusted for the host first, as OpenSSH does,
/// so a known host presents the key it is known by. `supported` is kept as is when no types are known.
pub fn host_key_preference(known_types: &[String], supported: &[&str]) -> Vec<String> {
    let algorithm_type = |algorithm: &str| match algorithm {
        "rsa-sha2-512" | "rsa-sha2-256" => "ssh-rsa".to_string(),
        other => other.to_string(),
    };
    let (mut first, rest): (Vec<String>, Vec<String>) = supported
        .iter()
        .map(|algorithm| algorithm.to_string())
        .partition(|algorithm| known_types.contains(&algorithm_type(algorithm)));
    first.extend(rest);
    first
}

/// Reads the key types trusted for `name`; a missing or unreadable file yields none.
pub fn known_key_types_file(path: &Path, name: &str) -> Vec<String> {
    read_known_hosts(path)
        .map(|contents| known_key_types(&contents, name))
        .unwrap_or_default()
}

/// Returns the file's text, or "" if missing. Non-UTF-8 bytes are replaced.
/// A relative path (no home folder) is never read, since it would depend on the working directory.
pub fn read_known_hosts(path: &Path) -> io::Result<String> {
    if !path.is_absolute() {
        return Ok(String::new());
    }
    match fs::read(path) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e),
    }
}

/// Reads and checks the known_hosts file; a missing file knows no hosts.
pub fn check_known_hosts_file(
    path: &Path,
    name: &str,
    key: &HostKey,
) -> io::Result<KnownHostStatus> {
    let contents = read_known_hosts(path)?;
    Ok(check_known_hosts(&contents, name, key))
}

/// Returns the known_hosts line that trusts `key` for `name`.
pub fn known_hosts_line(name: &str, key: &HostKey) -> String {
    format!("{name} {} {}", key.key_type, base64_encode(&key.blob, true))
}

/// Returns whether a name is a single known_hosts field: non-empty, no whitespace or control characters,
/// and not starting with "#" or "@".
pub fn is_valid_known_hosts_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['#', '@'])
        && !name.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Appends the key's line to known_hosts, creating the file and `~/.ssh` private to the user if needed.
pub fn append_known_host(path: &Path, name: &str, key: &HostKey) -> io::Result<()> {
    if !is_valid_known_hosts_name(name) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{name:?} can't be a known_hosts host name"),
        ));
    }
    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "there's no home folder to keep known_hosts in",
        ));
    }
    // A new ~/.ssh is created 0700; an existing one is left as it is
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        if !folder.exists() {
            create_private_dir_all(folder)?;
        }
    }
    let existing = match fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    // A new file is created 0600; ignored for an existing file
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(PRIVATE_FILE_MODE);
    }
    let mut file = options.open(path)?;
    let needs_newline = existing.is_some_and(|bytes| !bytes.is_empty() && !bytes.ends_with(b"\n"));
    let separator = if needs_newline { "\n" } else { "" };
    writeln!(file, "{separator}{}", known_hosts_line(name, key))?;
    file.flush()
}

/// Returns whether a comma-separated host pattern list matches the name.
fn host_matches(patterns: &str, name: &str) -> bool {
    if let Some(hashed) = patterns.strip_prefix("|1|") {
        return hashed_name_matches(hashed, name);
    }
    let mut matched = false;
    for pattern in patterns.split(',') {
        if let Some(negated) = pattern.strip_prefix('!') {
            if wildcard_match(negated, name) {
                return false;
            }
        } else if wildcard_match(pattern, name) {
            matched = true;
        }
    }
    matched
}

/// Returns whether a hashed known_hosts entry (`salt|hash`, HMAC-SHA1 of the name) matches.
fn hashed_name_matches(hashed: &str, name: &str) -> bool {
    let Some((salt, hash)) = hashed.split_once('|') else {
        return false;
    };
    let (Some(salt), Some(hash)) = (base64_decode(salt), base64_decode(hash)) else {
        return false;
    };
    let digest = PKey::hmac(&salt).and_then(|key| {
        let mut signer = Signer::new(MessageDigest::sha1(), &key)?;
        signer.sign_oneshot_to_vec(name.as_bytes())
    });
    digest.is_ok_and(|digest| digest == hash)
}

/// Returns whether a known_hosts pattern matches; `*` is any run of characters, `?` any one, case-insensitively.
fn wildcard_match(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.to_ascii_lowercase().chars().collect();
    let name: Vec<char> = name.to_ascii_lowercase().chars().collect();
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, n));
                p += 1;
            }
            Some(&c) if c == '?' || c == name[n] => {
                p += 1;
                n += 1;
            }
            _ => match star {
                Some((star_p, star_n)) => {
                    p = star_p + 1;
                    n = star_n + 1;
                    star = Some((star_p, star_n + 1));
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(bytes: &[u8], pad: bool) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            out.push(BASE64[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
        if pad {
            out.push_str(&"=="[..2 - (chunk.len() - 1)]);
        }
    }
    out
}

/// Decodes standard base64 with optional padding; `None` if it isn't base64.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=');
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut bits = 0u32;
    let mut count = 0;
    for c in text.bytes() {
        let value = BASE64.iter().position(|&b| b == c)? as u32;
        bits = bits << 6 | value;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}
