//! Identifies the drive an erase is for, so it never lands on another one.
//!
//! The kernel name (`sdb`) can be reused by a different stick plugged in while the password prompt is up.
//! So when Erase is confirmed, the disk's identity is read from sysfs: device number, size, removable flag,
//! disk sequence number, serial number, WWN and model, plus the volume's device number and size.
//! A drive with no serial number, WWN or disk sequence number can't be told apart and isn't erased.
//!
//! The identity is checked again right before the root script starts, and by the script before every step.
//! The script reads the same sysfs and udev files with `/bin/sh` and coreutils.
use crate::hosts::drive::kernel_device_name;
use crate::hosts::erase::{parent_disk, shell_quote};
use std::path::{Path, PathBuf};

/// The root script's exit codes when the drive changed before it did anything, and after some steps had run.
pub const CHANGED_BEFORE_ERASE: i32 = 3;
pub const CHANGED_DURING_ERASE: i32 = 4;

/// What the root script prints when the drive isn't the one confirmed.
pub const DRIVE_CHANGED_MARKER: &str = "fyndyr: the drive changed";

/// Why a drive with nothing unique to identify it isn't erased.
pub const UNIDENTIFIABLE_DRIVE: &str =
    "Fyndyr can\u{2019}t safely identify this drive, so it won\u{2019}t erase it.";

// Levels to search upward for the serial number: a USB stick keeps it on its USB device
const SERIAL_SEARCH_DEPTH: usize = 12;

/// Locations of `/sys`, `/dev` and `/run/udev/data`. Tests point these at a fake tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceRoots {
    pub sys: PathBuf,
    pub dev: PathBuf,
    pub udev: PathBuf,
}

impl Default for DeviceRoots {
    fn default() -> Self {
        Self {
            sys: PathBuf::from("/sys"),
            dev: PathBuf::from("/dev"),
            udev: PathBuf::from("/run/udev/data"),
        }
    }
}

/// A disk as sysfs describes it. Values are kept as the kernel writes them (trimmed); missing ones are empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiskIdentity {
    // Kernel name: "sdb"
    pub name: String,
    // major:minor, "8:16"
    pub dev: String,
    // In 512-byte sectors, as sysfs counts them
    pub size_sectors: String,
    // "1" when the kernel calls the media removable
    pub removable: String,
    // Linux 5.15+: new for every disk attached
    pub diskseq: String,
    // Serial from the device itself, else SCSI VPD page 0x80, else udev's ID_SERIAL_SHORT
    pub serial: String,
    // World Wide Name (SCSI / NVMe), when the drive has one
    pub wwid: String,
    pub model: String,
}

impl DiskIdentity {
    pub fn size_bytes(&self) -> u64 {
        self.size_sectors
            .parse::<u64>()
            .unwrap_or(0)
            .saturating_mul(512)
    }
}

/// The volume (partition) the user chose, on that disk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VolumeIdentity {
    // Kernel name: "sdb1"
    pub name: String,
    pub dev: String,
    pub size_sectors: String,
}

/// What Erase was confirmed for: the disk, and the volume if it is a partition.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EraseIdentity {
    pub disk: DiskIdentity,
    pub volume: Option<VolumeIdentity>,
}

/// Reads the current identity of `device` ("/dev/sdb1").
/// Fails if it or its disk is missing, or if sysfs lacks a serial number, WWN and disk sequence number.
pub fn read_erase_identity(roots: &DeviceRoots, device: &str) -> Result<EraseIdentity, String> {
    let disk_path = parent_disk(device).ok_or_else(|| {
        format!("Fyndyr can\u{2019}t tell which disk {device} is on, so it won\u{2019}t erase it.")
    })?;
    let disk_name = kernel_device_name(&disk_path);
    let volume_name = kernel_device_name(device);
    let sys = sys_root(roots);
    let block = sys.join("class/block").join(disk_name);
    if !block.is_dir() {
        return Err(format!("{disk_path} isn\u{2019}t connected any more."));
    }
    let dev = sysfs_value(&block.join("dev"));
    let size_sectors = sysfs_value(&block.join("size"));
    if !is_dev_number(&dev) || size_sectors.is_empty() {
        return Err(format!(
            "Fyndyr can\u{2019}t read which drive {disk_path} is, so it won\u{2019}t erase it."
        ));
    }
    let disk = DiskIdentity {
        name: disk_name.to_string(),
        dev,
        size_sectors,
        removable: sysfs_value(&block.join("removable")),
        diskseq: sysfs_value(&block.join("diskseq")),
        serial: find_serial(&sys, &block, &roots.udev),
        wwid: read_wwid(&block),
        model: sysfs_value(&block.join("device/model")),
    };
    if disk.serial.is_empty() && disk.wwid.is_empty() && disk.diskseq.is_empty() {
        return Err(UNIDENTIFIABLE_DRIVE.to_string());
    }
    let volume = if volume_name == disk_name {
        None
    } else {
        let part = block.join(volume_name);
        let dev = sysfs_value(&part.join("dev"));
        if !part.is_dir() || !is_dev_number(&dev) {
            return Err(format!("{device} isn\u{2019}t on {disk_path} any more."));
        }
        Some(VolumeIdentity {
            name: volume_name.to_string(),
            dev,
            size_sectors: sysfs_value(&part.join("size")),
        })
    };
    Ok(EraseIdentity { disk, volume })
}

/// Returns what differs between the confirmed drive and the current one ("serial number", "size"); empty if unchanged.
pub fn identity_differences(expected: &EraseIdentity, now: &EraseIdentity) -> Vec<&'static str> {
    let (a, b) = (&expected.disk, &now.disk);
    let mut differences: Vec<&'static str> = [
        (a.name != b.name, "disk"),
        (a.dev != b.dev, "device number"),
        (a.size_sectors != b.size_sectors, "size"),
        (a.removable != b.removable, "removable flag"),
        (a.diskseq != b.diskseq, "disk sequence number"),
        (a.serial != b.serial, "serial number"),
        (a.wwid != b.wwid, "WWN"),
        (a.model != b.model, "model"),
    ]
    .into_iter()
    .filter_map(|(differs, what)| differs.then_some(what))
    .collect();
    if expected.volume != now.volume {
        differences.push("volume");
    }
    differences
}

/// Checks, right before the root script starts, that the confirmed drive is still at its name. Fails with what changed.
pub fn verify_erase_identity(expected: &EraseIdentity, roots: &DeviceRoots) -> Result<(), String> {
    let device = match &expected.volume {
        Some(volume) => format!("/dev/{}", volume.name),
        None => format!("/dev/{}", expected.disk.name),
    };
    let now = read_erase_identity(roots, &device)?;
    let differences = identity_differences(expected, &now);
    if !differences.is_empty() {
        return Err(format!("{device}: {} changed", differences.join(", ")));
    }
    let mut nodes = vec![(&expected.disk.name, &expected.disk.dev)];
    if let Some(volume) = &expected.volume {
        nodes.push((&volume.name, &volume.dev));
    }
    for (name, dev) in nodes {
        if node_numbers(&roots.dev.join(name)).as_deref() != Some(dev.as_str()) {
            return Err(format!(
                "{} isn\u{2019}t device {dev} any more",
                roots.dev.join(name).display()
            ));
        }
    }
    Ok(())
}

/// Returns the major:minor of a device node, following symlinks; `None` if it is gone.
fn node_numbers(path: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let rdev = std::fs::metadata(path).ok()?.rdev();
    // glibc's encoding (gnu_dev_major / gnu_dev_minor)
    let major = ((rdev >> 32) & 0xffff_f000) | ((rdev >> 8) & 0x0fff);
    let minor = ((rdev >> 12) & 0xffff_ff00) | (rdev & 0x00ff);
    Some(format!("{major}:{minor}"))
}

/// Returns the shell functions that check the drive inside the root script, followed by the check itself.
/// Any difference prints `fyndyr: the drive changed (...)` and exits with `$fyndyr_stage`.
///
/// `fyndyr_disk`, `fyndyr_volume` and `fyndyr_partition <name>` stay defined for checks before later steps.
pub fn identity_check_script(identity: &EraseIdentity, roots: &DeviceRoots) -> String {
    let disk = &identity.disk;
    let sys = roots.sys.to_string_lossy();
    let dev = roots.dev.to_string_lossy();
    let name = shell_quote(&disk.name);
    let mut script = format!(
        r#"unset IFS
fyndyr_sys=$(readlink -f {sys}) || fyndyr_sys={sys}
fyndyr_dev={dev}
fyndyr_udev={udev}
fyndyr_stage={before}
fyndyr_changed() {{ echo "{marker} ($1)" >&2; exit "$fyndyr_stage"; }}
fyndyr_get() {{ v=; if [ -r "$1" ]; then read -r v < "$1" || :; fi; }}
fyndyr_expect() {{ fyndyr_get "$1"; [ "$v" = "$2" ] || fyndyr_changed "$3"; }}
fyndyr_node() {{
  [ -e "$fyndyr_dev/$1" ] || fyndyr_changed "$fyndyr_dev/$1 is gone"
  fyndyr_hex=$(stat -L -c '%t:%T' "$fyndyr_dev/$1") || fyndyr_changed "$fyndyr_dev/$1 can't be read"
  [ "$(printf '%d:%d' "0x${{fyndyr_hex%:*}}" "0x${{fyndyr_hex#*:}}")" = "$2" ] || fyndyr_changed "$fyndyr_dev/$1 is another device"
}}
fyndyr_device_serial() {{
  v=; fyndyr_at=$(readlink -f "$1/device") || return 0; fyndyr_up=0
  while [ "$fyndyr_up" -lt {depth} ]; do
    case "$fyndyr_at" in "$fyndyr_sys"/devices/*) ;; *) return 0 ;; esac
    if [ -r "$fyndyr_at/serial" ]; then fyndyr_get "$fyndyr_at/serial"; return 0; fi
    if [ -e "$fyndyr_at/idVendor" ]; then return 0; fi
    fyndyr_at=${{fyndyr_at%/*}}; fyndyr_up=$((fyndyr_up+1))
  done
}}
fyndyr_vpd_serial() {{
  v=; [ -r "$1" ] || return 0
  v=$(tail -c +5 "$1" | tr -d '\000\r\n') || v=
  [ -z "$(printf '%s' "$v" | tr -d '\040-\176')" ] || {{ v=; return 0; }}
  while :; do case "$v" in ' '*) v=${{v# }} ;; *' ') v=${{v% }} ;; *) break ;; esac; done
}}
fyndyr_udev_serial() {{
  v=; [ -r "$1" ] || return 0
  while read -r fyndyr_line || [ -n "$fyndyr_line" ]; do
    case "$fyndyr_line" in E:ID_SERIAL_SHORT=*) v=${{fyndyr_line#E:ID_SERIAL_SHORT=}}; return 0 ;; esac
  done < "$1"
}}
fyndyr_serial() {{
  fyndyr_device_serial "$1"
  [ -n "$v" ] || fyndyr_vpd_serial "$1/device/vpd_pg80"
  [ -n "$v" ] || fyndyr_udev_serial "$fyndyr_udev/b$2"
}}
fyndyr_disk() {{
  b="$fyndyr_sys/class/block/"{name}
  [ -d "$b" ] || fyndyr_changed {gone}
  fyndyr_expect "$b/dev" {dev_number} 'device number'
  fyndyr_expect "$b/size" {size} 'size'
  fyndyr_expect "$b/removable" {removable} 'removable flag'
  fyndyr_expect "$b/diskseq" {diskseq} 'disk sequence number'
  fyndyr_get "$b/wwid"; [ -n "$v" ] || fyndyr_get "$b/device/wwid"
  [ "$v" = {wwid} ] || fyndyr_changed 'WWN'
  fyndyr_expect "$b/device/model" {model} 'model'
  fyndyr_serial "$b" {dev_number}; [ "$v" = {serial} ] || fyndyr_changed 'serial number'
  fyndyr_node {name} {dev_number}
}}
fyndyr_partition() {{
  b="$fyndyr_sys/class/block/"{name}"/$1"
  [ -d "$b" ] || fyndyr_changed "$1 isn't on "{name}
  fyndyr_get "$b/dev"; [ -n "$v" ] || fyndyr_changed "$1 has no device number"
  fyndyr_node "$1" "$v"
}}
"#,
        sys = shell_quote(&sys),
        dev = shell_quote(&dev),
        udev = shell_quote(&roots.udev.to_string_lossy()),
        before = CHANGED_BEFORE_ERASE,
        marker = DRIVE_CHANGED_MARKER,
        depth = SERIAL_SEARCH_DEPTH,
        gone = shell_quote(&format!("{} is gone", disk.name)),
        dev_number = shell_quote(&disk.dev),
        size = shell_quote(&disk.size_sectors),
        removable = shell_quote(&disk.removable),
        diskseq = shell_quote(&disk.diskseq),
        wwid = shell_quote(&disk.wwid),
        model = shell_quote(&disk.model),
        serial = shell_quote(&disk.serial),
    );
    match &identity.volume {
        Some(volume) => script.push_str(&format!(
            r#"fyndyr_volume() {{
  b="$fyndyr_sys/class/block/"{name}/{volume}
  [ -d "$b" ] || fyndyr_changed {gone}
  fyndyr_expect "$b/dev" {dev_number} 'volume device number'
  fyndyr_expect "$b/size" {size} 'volume size'
  fyndyr_node {volume} {dev_number}
}}
"#,
            volume = shell_quote(&volume.name),
            gone = shell_quote(&format!("{} isn't on {}", volume.name, disk.name)),
            dev_number = shell_quote(&volume.dev),
            size = shell_quote(&volume.size_sectors),
        )),
        None => script.push_str("fyndyr_volume() { :; }\n"),
    }
    script.push_str("fyndyr_disk\nfyndyr_volume\n");
    script
}

/// Returns the sysfs path with symlinks resolved, as `readlink -f` gives it to the script.
fn sys_root(roots: &DeviceRoots) -> PathBuf {
    std::fs::canonicalize(&roots.sys).unwrap_or_else(|_| roots.sys.clone())
}

/// Returns the first line of a sysfs file, trimmed, as the shell's `read -r` gives it; empty if there is no such file.
fn sysfs_value(path: &Path) -> String {
    std::fs::read(path)
        .map(|bytes| {
            let text = String::from_utf8_lossy(&bytes);
            text.lines()
                .next()
                .unwrap_or("")
                .trim_matches([' ', '\t'])
                .to_string()
        })
        .unwrap_or_default()
}

fn is_dev_number(text: &str) -> bool {
    text.split_once(':').is_some_and(|(major, minor)| {
        [major, minor]
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
    })
}

fn read_wwid(block: &Path) -> String {
    let wwid = sysfs_value(&block.join("wwid"));
    if wwid.is_empty() {
        sysfs_value(&block.join("device/wwid"))
    } else {
        wwid
    }
}

/// Returns the disk's serial number, found as the root script does: on its own or USB device,
/// else SCSI VPD page 0x80, else udev's ID_SERIAL_SHORT. Empty if none has it.
fn find_serial(sys: &Path, block: &Path, udev: &Path) -> String {
    let serial = device_serial(sys, block);
    if !serial.is_empty() {
        return serial;
    }
    let serial = vpd_serial(&block.join("device/vpd_pg80"));
    if !serial.is_empty() {
        return serial;
    }
    let dev = sysfs_value(&block.join("dev"));
    udev_serial(&udev.join(format!("b{dev}")))
}

/// Returns the serial number nearest the disk: its own device's or its USB device's.
/// A USB device without one ends the search, so a hub's or the bus's serial is never used.
fn device_serial(sys: &Path, block: &Path) -> String {
    let devices = sys.join("devices");
    let Ok(mut dir) = std::fs::canonicalize(block.join("device")) else {
        return String::new();
    };
    for _ in 0..SERIAL_SEARCH_DEPTH {
        if !dir.starts_with(&devices) || dir == devices {
            break;
        }
        let serial = dir.join("serial");
        if std::fs::File::open(&serial).is_ok() {
            return sysfs_value(&serial);
        }
        if dir.join("idVendor").exists() {
            break;
        }
        if !dir.pop() {
            break;
        }
    }
    String::new()
}

/// Returns the serial number in a SCSI VPD page 0x80: the bytes after the 4-byte header, without NULs,
/// line breaks or padding spaces. Empty unless it is all printable ASCII, which the root script can compare.
fn vpd_serial(path: &Path) -> String {
    let Ok(bytes) = std::fs::read(path) else {
        return String::new();
    };
    let serial: Vec<u8> = bytes
        .iter()
        .skip(4)
        .copied()
        .filter(|byte| !matches!(byte, b'\0' | b'\r' | b'\n'))
        .collect();
    if !serial.iter().all(|byte| (b' '..=b'~').contains(byte)) {
        return String::new();
    }
    String::from_utf8_lossy(&serial)
        .trim_matches(' ')
        .to_string()
}

/// Returns ID_SERIAL_SHORT from udev's record of a block device. Not ID_SERIAL, which udev
/// fabricates from vendor and model for drives without a serial.
fn udev_serial(path: &Path) -> String {
    let Ok(text) = std::fs::read_to_string(path) else {
        return String::new();
    };
    text.lines()
        .find_map(|line| {
            line.trim_matches([' ', '\t'])
                .strip_prefix("E:ID_SERIAL_SHORT=")
                .map(str::to_string)
        })
        .unwrap_or_default()
}
