use std::path::{Path, PathBuf};

/// Contents search of the whole computer skips files larger than this.
pub const COMPUTER_MAX_CONTENT_SIZE: u64 = 64 * 1024 * 1024;

/// Virtual file systems that hold no user files.
const PSEUDO_FS_TYPES: &[&str] = &[
    "autofs",
    "binfmt_misc",
    "bpf",
    "cgroup",
    "cgroup2",
    "configfs",
    "debugfs",
    "devfs",
    "devpts",
    "devtmpfs",
    "efivarfs",
    "fusectl",
    "hugetlbfs",
    "mqueue",
    "nsfs",
    "proc",
    "pstore",
    "rpc_pipefs",
    "securityfs",
    "selinuxfs",
    "sysfs",
    "tracefs",
];

/// File systems on other machines.
const NETWORK_FS_TYPES: &[&str] = &[
    "9p",
    "afpfs",
    "afs",
    "ceph",
    "cifs",
    "davfs",
    "glusterfs",
    "lustre",
    "ncpfs",
    "nfs",
    "nfs4",
    "smb3",
    "smbfs",
    "sshfs",
    "webdav",
];

/// Folders skipped even if the mount table can't be read.
#[cfg(target_os = "macos")]
pub const SYSTEM_SKIP_PATHS: &[&str] = &["/dev", "/System/Volumes", "/private/var/vm"];
#[cfg(not(target_os = "macos"))]
pub const SYSTEM_SKIP_PATHS: &[&str] = &["/proc", "/sys", "/dev", "/run"];

/// Virtual folders skipped on remote (SFTP) hosts.
pub const REMOTE_SKIP_PATHS: &[&str] = &["/proc", "/sys", "/dev", "/run"];

/// Returns whether a file system type is virtual or network, e.g. "proc" or "fuse.sshfs".
pub fn is_skipped_fs_type(fs_type: &str) -> bool {
    let base = fs_type.strip_prefix("fuse.").unwrap_or(fs_type);
    PSEUDO_FS_TYPES.contains(&base)
        || NETWORK_FS_TYPES.contains(&base)
        || fs_type.starts_with("fuse.rclone")
}

/// Returns mount points of virtual and network file systems, plus fixed system folders, never `/`.
pub fn local_skip_paths() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = SYSTEM_SKIP_PATHS.iter().map(PathBuf::from).collect();
    paths.extend(
        mount_table()
            .into_iter()
            .filter(|(_, fs_type)| is_skipped_fs_type(fs_type))
            .map(|(mount_point, _)| mount_point),
    );
    paths.retain(|path| path.parent().is_some());
    paths.sort();
    paths.dedup();
    paths
}

pub fn remote_skip_paths() -> Vec<PathBuf> {
    REMOTE_SKIP_PATHS.iter().map(PathBuf::from).collect()
}

#[cfg(target_os = "linux")]
fn mount_table() -> Vec<(PathBuf, String)> {
    std::fs::read_to_string("/proc/self/mountinfo")
        .map(|info| parse_mountinfo(&info))
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn mount_table() -> Vec<(PathBuf, String)> {
    std::process::Command::new("/sbin/mount")
        .output()
        .map(|out| parse_mount_output(&String::from_utf8_lossy(&out.stdout)))
        .unwrap_or_default()
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn mount_table() -> Vec<(PathBuf, String)> {
    Vec::new()
}

/// Parses mount points and types from Linux /proc/self/mountinfo, e.g.
/// `36 35 98:0 / /mnt/data rw,noatime master:1 - ext3 /dev/root rw`.
pub fn parse_mountinfo(info: &str) -> Vec<(PathBuf, String)> {
    info.lines()
        .filter_map(|line| {
            let (mount, fs) = line.split_once(" - ")?;
            let mount_point = mount.split(' ').nth(4)?;
            let fs_type = fs.split(' ').next()?;
            Some((unescape_mount_point(mount_point), fs_type.to_string()))
        })
        .collect()
}

/// Parses mount points and types from macOS `mount`, e.g.
/// `//user@server/share on /Volumes/share (smbfs, nodev, nosuid, mounted by user)`.
pub fn parse_mount_output(output: &str) -> Vec<(PathBuf, String)> {
    output
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once(" on ")?;
            let (mount_point, options) = rest.rsplit_once(" (")?;
            let fs_type = options.split([',', ')']).next()?.trim();
            Some((PathBuf::from(mount_point), fs_type.to_string()))
        })
        .collect()
}

/// Decodes mountinfo's octal escapes for space, tab, newline and backslash, like `\040`.
fn unescape_mount_point(raw: &str) -> PathBuf {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let octal = bytes.get(i + 1..i + 4).and_then(|digits| {
            std::str::from_utf8(digits)
                .ok()
                .and_then(|d| u8::from_str_radix(d, 8).ok())
        });
        match (bytes[i], octal) {
            (b'\\', Some(byte)) => {
                out.push(byte);
                i += 4;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    Path::new(&*String::from_utf8_lossy(&out)).to_path_buf()
}
