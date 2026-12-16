//! Finds removable Linux volumes that aren't mounted.
//!
//! `sysinfo` builds the host list from `/proc/mounts`, so a newly plugged-in USB stick or never-mounted
//! memory card is invisible. `lsblk` lists every block device; `/sys/block` and `/dev/disk/by-id/usb-*`
//! are the fallback.
//!
//! Lists partitions of a removable disk, or the disk itself when it has none. Internal disks, optical
//! drives and loop devices are left out. Not used on macOS.

use crate::hosts::disk_actions::{canonical_node, is_system_volume};
use crate::hosts::drive::{kernel_device_name, looks_like_device, Drive};
use crate::hosts::erase::parent_disk;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
use crate::hosts::disk_actions::resolve_on_path;
#[cfg(target_os = "linux")]
use std::process::{Command, Stdio};

/// Kernel `size` files count 512-byte sectors, whatever the logical block size.
const SECTOR_SIZE: u64 = 512;

/// One Linux block device, mounted or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinuxBlock {
    /// `/dev/sdb1`.
    pub device: String,
    /// lsblk TYPE: "disk", "part", "loop", "rom", ...
    pub dev_type: String,
    /// Size in bytes.
    pub size: u64,
    pub file_system: String,
    /// Filesystem volume label, when udev or lsblk knows it.
    pub label: String,
    /// Empty when nothing is mounted here.
    pub mount_point: String,
    /// `/sys/block/<disk>/removable` is 1: the kernel's "media can be removed" flag, not "this is a USB disk".
    pub media_removable: bool,
    /// Bus, lowercased: "usb", "sata", "nvme", or empty.
    pub transport: String,
    /// "SSD", "HDD", or empty.
    pub kind: String,
}

/// Returns the block devices on this Linux computer, or empty on failure. Not used on macOS.
#[cfg(target_os = "linux")]
pub fn current_linux_blocks() -> Vec<LinuxBlock> {
    let mut blocks = match lsblk_pairs() {
        Some(text) => parse_lsblk_pairs(&text),
        None => {
            let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
            read_sysfs_blocks(
                Path::new("/sys/block"),
                &mounts,
                Some(Path::new("/run/udev/data")),
            )
        }
    };
    // lsblk's TRAN comes from udev and can be blank on a newly inserted stick; sysfs and usb- by-id links are authoritative.
    let usb = usb_kernel_names(Path::new("/sys/block"), Path::new("/dev/disk/by-id"));
    mark_usb_transport(&mut blocks, &usb);
    blocks
}

/// Parses `lsblk -b -P` output (one device per line of KEY="value" pairs).
pub fn parse_lsblk_pairs(text: &str) -> Vec<LinuxBlock> {
    text.lines()
        .filter_map(|line| {
            let pairs = parse_pair_line(line);
            if pairs.is_empty() {
                return None;
            }
            let name = pair(&pairs, "NAME");
            if name.is_empty() {
                return None;
            }
            let kind = match pair(&pairs, "ROTA").as_str() {
                "1" => "HDD".to_string(),
                "0" => "SSD".to_string(),
                _ => String::new(),
            };
            Some(LinuxBlock {
                device: device_path(&name),
                dev_type: pair(&pairs, "TYPE").to_ascii_lowercase(),
                size: pair(&pairs, "SIZE").parse().unwrap_or(0),
                file_system: pair(&pairs, "FSTYPE"),
                label: pair(&pairs, "LABEL"),
                mount_point: pair(&pairs, "MOUNTPOINT"),
                media_removable: pair(&pairs, "RM") == "1",
                transport: pair(&pairs, "TRAN").to_ascii_lowercase(),
                kind,
            })
        })
        .collect()
}

/// Returns the unmounted removable volumes to add to the host list, skipping a whole disk that has partitions.
/// `mounted` is the sysinfo list.
pub fn unmounted_removable_drives(blocks: &[LinuxBlock], mounted: &[Drive]) -> Vec<Drive> {
    let mut groups: BTreeMap<String, Vec<LinuxBlock>> = BTreeMap::new();
    for block in dedup_blocks(blocks) {
        if !is_disk_or_part(&block.dev_type) {
            continue;
        }
        let Some(disk) = parent_disk(&block.device) else {
            continue;
        };
        groups.entry(disk).or_default().push(block);
    }

    let mut found = Vec::new();
    for (disk, nodes) in groups {
        if !nodes.iter().any(is_external) {
            continue;
        }
        let kind = group_kind(&nodes);
        let partitions: Vec<&LinuxBlock> =
            nodes.iter().filter(|node| node.device != disk).collect();
        let volumes: Vec<&LinuxBlock> = if partitions.is_empty() {
            nodes.iter().filter(|node| node.device == disk).collect()
        } else {
            partitions
        };
        for volume in volumes {
            // Mounted file systems are already in the sysinfo list; size 0 is an empty reader or placeholder.
            if volume.size == 0 || !volume.mount_point.is_empty() || already_shown(volume, mounted)
            {
                continue;
            }
            found.push(drive_from(volume, &kind));
        }
    }
    found
}

/// Gives each volume the kernel device (`/dev/sdb1`) that lsblk or sysfs knows.
///
/// sysinfo names a mount as `/proc/mounts` does: `/dev/sdb1`, a label ("USB STICK"), the mount folder,
/// or `/dev/disk/by-uuid/...`. Mount, First Aid and Erase need a node `parent_disk` understands.
/// A system volume is never marked removable here.
pub fn assign_kernel_devices(drives: &mut [Drive], blocks: &[LinuxBlock]) {
    for drive in drives.iter_mut() {
        let Some(block) = block_for_drive(drive, blocks) else {
            continue;
        };
        if !has_kernel_disk(drive) {
            if drive.label.is_empty() && drive_kernel_key(drive).is_none() {
                let name = drive.name.trim();
                // A mount folder is not a volume label.
                if !name.is_empty() && !name.starts_with('/') {
                    drive.label = name.to_string();
                }
            }
            drive.name.clone_from(&block.device);
        }
        if drive.mount_point.trim().is_empty() && !block.mount_point.is_empty() {
            drive.mount_point.clone_from(&block.mount_point);
            drive.unmounted = false;
        } else if drive.mount_point.trim().is_empty() && block.mount_point.is_empty() {
            drive.unmounted = true;
        }
        if drive.file_system.is_empty() {
            drive.file_system.clone_from(&block.file_system);
        }
        if drive.label.is_empty() {
            drive.label.clone_from(&block.label);
        }
        // Checked after the mount point is filled in, so "/" stays a system volume and is never offered for Erase.
        if block_is_external(block, blocks) && !is_system_volume(drive) {
            drive.is_removable = true;
            if !matches!(drive.drive_type.as_str(), "Root" | "Boot" | "Home") {
                drive.drive_type = "Removable".to_string();
            }
        }
    }
}

/// Finds the block device for this volume: same device, same mount folder, or same label when the drive's name isn't a device node.
fn block_for_drive<'a>(drive: &Drive, blocks: &'a [LinuxBlock]) -> Option<&'a LinuxBlock> {
    let key = drive_kernel_key(drive);
    let mount = normalize_mount(&drive.mount_point);
    let name = drive.name.trim();
    blocks.iter().find(|block| {
        if !is_disk_or_part(&block.dev_type) || parent_disk(&block.device).is_none() {
            return false;
        }
        if key.as_deref() == Some(kernel_device_name(&block.device)) {
            return true;
        }
        let block_mount = normalize_mount(&block.mount_point);
        if !mount.is_empty() && mount == block_mount {
            return true;
        }
        // A by-uuid path is a device path, so only a shared mount folder may retarget it; a label match could pick the wrong stick.
        if key.is_some() {
            return false;
        }
        if !block.label.is_empty() && block.label == name {
            return mount.is_empty() || mount == block_mount;
        }
        if !block_mount.is_empty() && (name == block_mount || name == mount_file_name(&block_mount))
        {
            return mount.is_empty() || mount == block_mount;
        }
        false
    })
}

fn block_is_external(block: &LinuxBlock, blocks: &[LinuxBlock]) -> bool {
    if is_external(block) {
        return true;
    }
    let Some(disk) = parent_disk(&block.device) else {
        return false;
    };
    blocks
        .iter()
        .any(|other| other.device == disk && is_external(other))
}

/// Returns the kernel name when `drive.name` is a `/dev` path, including by-uuid; `None` for a volume label.
fn drive_kernel_key(drive: &Drive) -> Option<String> {
    let name = drive.name.trim();
    if name.starts_with("/dev/") || looks_like_device(name) {
        // Resolves by-uuid and by-label links, so such a stick isn't listed twice.
        Some(kernel_device_name(&canonical_node(name)).to_string())
    } else {
        None
    }
}

fn has_kernel_disk(drive: &Drive) -> bool {
    let name = drive.name.trim();
    let path = if name.starts_with("/dev/") {
        name.to_string()
    } else if looks_like_device(name) {
        format!("/dev/{name}")
    } else {
        return false;
    };
    parent_disk(&path).is_some()
}

fn normalize_mount(mount: &str) -> String {
    let trimmed = mount.trim();
    if trimmed.is_empty() || trimmed == "/" {
        trimmed.to_string()
    } else {
        trimmed.trim_end_matches('/').to_string()
    }
}

fn mount_file_name(mount: &str) -> String {
    std::path::Path::new(mount)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Sets `transport` to usb when sysfs or a by-id link says so, including partitions whose TRAN was blank.
pub fn mark_usb_transport(blocks: &mut [LinuxBlock], usb_names: &HashSet<String>) {
    for block in blocks {
        let name = kernel_device_name(&block.device);
        let parent_is_usb = parent_disk(&block.device)
            .is_some_and(|disk| usb_names.contains(kernel_device_name(&disk)));
        if usb_names.contains(name) || parent_is_usb {
            block.transport = "usb".to_string();
        }
    }
}

/// Returns the kernel names (`sdb`, `sdb1`) of USB disks, found through `/sys/block` device links or `/dev/disk/by-id/usb-*`.
pub fn usb_kernel_names(sys_block: &Path, by_id: &Path) -> HashSet<String> {
    let mut names = HashSet::new();
    if let Ok(entries) = std::fs::read_dir(sys_block) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !sysfs_path_is_usb(&entry.path()) {
                continue;
            }
            names.insert(name.clone());
            let Ok(children) = std::fs::read_dir(entry.path()) else {
                continue;
            };
            for child in children.flatten() {
                let child_name = child.file_name().to_string_lossy().into_owned();
                if is_partition_name(&name, &child_name) {
                    names.insert(child_name);
                }
            }
        }
    }
    if let Ok(entries) = std::fs::read_dir(by_id) {
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().into_owned();
            if !file_name.starts_with("usb-") {
                continue;
            }
            if let Some(dev) = symlink_file_name(&entry.path()) {
                names.insert(dev);
            }
        }
    }
    names
}

/// Lists block devices under a `/sys/block` tree. `udev_data` is `/run/udev/data` (files named `b8:17`), used for file system type and label.
pub fn read_sysfs_blocks(
    sys_block: &Path,
    mounts: &str,
    udev_data: Option<&Path>,
) -> Vec<LinuxBlock> {
    let Ok(entries) = std::fs::read_dir(sys_block) else {
        tracing::debug!("no block devices in {}", sys_block.display());
        return Vec::new();
    };
    let mut disks: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    disks.sort();

    let mut blocks = Vec::new();
    for disk_path in disks {
        let Some(name) = disk_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
        else {
            continue;
        };
        let disk = block_from_sysfs(&disk_path, &name, "disk", mounts, udev_data);
        let usb = disk.transport == "usb";
        let media_removable = disk.media_removable;
        let kind = disk.kind.clone();
        blocks.push(disk);

        let Ok(children) = std::fs::read_dir(&disk_path) else {
            continue;
        };
        let mut parts: Vec<PathBuf> = children
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|child| is_partition_name(&name, child))
            })
            .collect();
        parts.sort();
        for part_path in parts {
            let Some(part_name) = part_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
            else {
                continue;
            };
            let mut part = block_from_sysfs(&part_path, &part_name, "part", mounts, udev_data);
            if usb {
                part.transport = "usb".to_string();
            }
            if media_removable {
                part.media_removable = true;
            }
            if part.kind.is_empty() {
                part.kind = kind.clone();
            }
            blocks.push(part);
        }
    }
    blocks
}

#[cfg(target_os = "linux")]
fn lsblk_pairs() -> Option<String> {
    let program = resolve_on_path("lsblk")?;
    let output = match Command::new(&program)
        .args([
            "-b",
            "-P",
            "-n",
            "-o",
            "NAME,TYPE,SIZE,FSTYPE,LABEL,MOUNTPOINT,RM,TRAN,ROTA",
        ])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
    {
        Ok(output) => output,
        Err(e) => {
            tracing::warn!("couldn't run {}: {e}", program.display());
            return None;
        }
    };
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        tracing::warn!("lsblk exited {:?}: {err}", output.status.code());
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn pair(pairs: &HashMap<String, String>, key: &str) -> String {
    pairs.get(key).cloned().unwrap_or_default()
}

/// Parses one `KEY="value"` line. Values may contain spaces; `\"`, `\\` and `\xHH` are escaped as lsblk -P writes them.
fn parse_pair_line(line: &str) -> HashMap<String, String> {
    let bytes = line.as_bytes();
    let mut pairs = HashMap::new();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let key_start = i;
        while i < bytes.len() && bytes[i] != b'=' && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            break;
        }
        let key = line[key_start..i].to_string();
        i += 1;
        let Some(value) = read_quoted(line, &mut i) else {
            break;
        };
        pairs.insert(key, value);
    }
    pairs
}

fn read_quoted(line: &str, i: &mut usize) -> Option<String> {
    let bytes = line.as_bytes();
    if *i >= bytes.len() || bytes[*i] != b'"' {
        return None;
    }
    *i += 1;
    let start = *i;
    while *i < bytes.len() {
        if bytes[*i] == b'\\' {
            // Skips the escaped character so `\"` doesn't end the value.
            *i = (*i + 2).min(bytes.len());
            continue;
        }
        if bytes[*i] == b'"' {
            let raw = &line[start..*i];
            *i += 1;
            return Some(unescape_lsblk(raw));
        }
        *i += 1;
    }
    None
}

fn unescape_lsblk(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            match bytes[i + 1] {
                b'\\' => {
                    out.push(b'\\');
                    i += 2;
                }
                b'"' => {
                    out.push(b'"');
                    i += 2;
                }
                b'x' if i + 3 < bytes.len() => {
                    let hex = &value[i + 2..i + 4];
                    if let Ok(byte) = u8::from_str_radix(hex, 16) {
                        out.push(byte);
                        i += 4;
                    } else {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
                _ => {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn device_path(name: &str) -> String {
    if name.is_empty() || name.starts_with("/dev/") {
        name.to_string()
    } else {
        format!("/dev/{name}")
    }
}

fn is_disk_or_part(dev_type: &str) -> bool {
    dev_type == "disk" || dev_type == "part"
}

/// Returns whether a device is on the USB bus, or is a memory card the kernel marks removable (mmcblk with removable=1).
/// An internal eMMC has removable=0 and stays out.
fn is_external(block: &LinuxBlock) -> bool {
    if block.transport.eq_ignore_ascii_case("usb") {
        return true;
    }
    block.media_removable && kernel_device_name(&block.device).starts_with("mmcblk")
}

fn group_kind(nodes: &[LinuxBlock]) -> String {
    nodes
        .iter()
        .find_map(|node| {
            let kind = node.kind.trim();
            if kind.is_empty() {
                None
            } else {
                Some(kind.to_string())
            }
        })
        .unwrap_or_default()
}

fn already_shown(volume: &LinuxBlock, mounted: &[Drive]) -> bool {
    let name = kernel_device_name(&volume.device);
    mounted.iter().any(|drive| {
        drive_kernel_key(drive).as_deref() == Some(name)
            || (!volume.mount_point.is_empty() && drive.mount_point == volume.mount_point)
    })
}

fn drive_from(volume: &LinuxBlock, kind: &str) -> Drive {
    let kind = if volume.kind.is_empty() {
        kind.to_string()
    } else {
        volume.kind.clone()
    };
    Drive {
        name: device_path(&volume.device),
        mount_point: String::new(),
        file_system: volume.file_system.clone(),
        kind,
        drive_type: "Removable".into(),
        is_removable: true,
        total_space: volume.size,
        available_space: 0,
        unmounted: true,
        label: volume.label.clone(),
    }
}

fn dedup_blocks(blocks: &[LinuxBlock]) -> Vec<LinuxBlock> {
    let mut order = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for block in blocks {
        if block.device.is_empty() {
            continue;
        }
        if let Some(&pos) = index.get(&block.device) {
            fill_blanks(&mut order[pos], block);
        } else {
            index.insert(block.device.clone(), order.len());
            order.push(block.clone());
        }
    }
    order
}

fn fill_blanks(into: &mut LinuxBlock, from: &LinuxBlock) {
    if into.size == 0 {
        into.size = from.size;
    }
    if into.file_system.is_empty() {
        into.file_system.clone_from(&from.file_system);
    }
    if into.label.is_empty() {
        into.label.clone_from(&from.label);
    }
    if into.mount_point.is_empty() {
        into.mount_point.clone_from(&from.mount_point);
    }
    if into.transport.is_empty() {
        into.transport.clone_from(&from.transport);
    }
    if into.kind.is_empty() {
        into.kind.clone_from(&from.kind);
    }
    if into.dev_type.is_empty() {
        into.dev_type.clone_from(&from.dev_type);
    }
    into.media_removable |= from.media_removable;
}

/// Returns the disk a partition is on: `sdb` for `sdb1`, and likewise for `nvme0n1p1` and `mmcblk0p1`.
fn is_partition_name(disk: &str, child: &str) -> bool {
    let Some(rest) = child.strip_prefix(disk) else {
        return false;
    };
    let rest = rest.strip_prefix('p').unwrap_or(rest);
    !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
}

fn block_from_sysfs(
    dir: &Path,
    name: &str,
    dev_type: &str,
    mounts: &str,
    udev_data: Option<&Path>,
) -> LinuxBlock {
    let device = device_path(name);
    let (mount_point, mounted_fs) = mount_of(mounts, &device);
    let (udev_fs, label) = udev_identity(dir, udev_data);
    let file_system = if mounted_fs.is_empty() {
        udev_fs
    } else {
        mounted_fs
    };
    LinuxBlock {
        device,
        dev_type: dev_type.to_string(),
        size: read_u64(&dir.join("size")).saturating_mul(SECTOR_SIZE),
        file_system,
        label,
        mount_point,
        media_removable: read_text(&dir.join("removable")).trim() == "1",
        transport: if sysfs_path_is_usb(dir) {
            "usb".to_string()
        } else {
            String::new()
        },
        kind: match read_text(&dir.join("queue/rotational")).trim() {
            "1" => "HDD".to_string(),
            "0" => "SSD".to_string(),
            _ => String::new(),
        },
    }
}

/// Returns the mount point and file system type for `device` from `/proc/mounts` text.
fn mount_of(mounts: &str, device: &str) -> (String, String) {
    for line in mounts.lines() {
        let mut fields = line.split_whitespace();
        let Some(source) = fields.next() else {
            continue;
        };
        let Some(mount_point) = fields.next() else {
            continue;
        };
        let fstype = fields.next().unwrap_or("");
        let source = unescape_mount_field(source);
        // /proc/mounts may name the stick by uuid or label; it is still this partition.
        if canonical_node(&source) == canonical_node(device) || source == device {
            return (unescape_mount_field(mount_point), fstype.to_string());
        }
    }
    (String::new(), String::new())
}

/// Decodes `/proc/mounts` escapes: space `\040`, tab `\011`, newline `\012`, backslash `\134`.
fn unescape_mount_field(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && i + 3 < bytes.len()
            && bytes[i + 1..i + 4]
                .iter()
                .all(|b| (b'0'..=b'7').contains(b))
        {
            let value = (bytes[i + 1] - b'0') as u32 * 64
                + (bytes[i + 2] - b'0') as u32 * 8
                + (bytes[i + 3] - b'0') as u32;
            if let Ok(byte) = u8::try_from(value) {
                out.push(byte);
                i += 4;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn udev_identity(block_dir: &Path, udev_data: Option<&Path>) -> (String, String) {
    let Some(dir) = udev_data else {
        return (String::new(), String::new());
    };
    let dev = read_text(&block_dir.join("dev"));
    let dev = dev.trim();
    if dev.is_empty() {
        return (String::new(), String::new());
    }
    let text = read_text(&dir.join(format!("b{dev}")));
    let mut fstype = String::new();
    let mut label = String::new();
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("E:ID_FS_TYPE=") {
            fstype = unescape_lsblk(value);
        } else if let Some(value) = line.strip_prefix("E:ID_FS_LABEL=") {
            label = unescape_lsblk(value);
        }
    }
    (fstype, label)
}

fn sysfs_path_is_usb(block_dir: &Path) -> bool {
    let candidates = [block_dir.to_path_buf(), block_dir.join("device")];
    candidates.iter().any(|path| {
        std::fs::read_link(path).is_ok_and(|target| path_has_usb_component(&target))
            || std::fs::canonicalize(path).is_ok_and(|target| path_has_usb_component(&target))
    })
}

/// Returns whether a path component is `usb` or `usb1`, `usb2`, ... (not `usbmon`).
fn path_has_usb_component(path: &Path) -> bool {
    path.components().any(|component| {
        let text = component.as_os_str().to_string_lossy();
        let bytes = text.as_bytes();
        bytes.starts_with(b"usb")
            && (bytes.len() == 3 || bytes.get(3).is_some_and(|b| b.is_ascii_digit()))
    })
}

fn symlink_file_name(path: &Path) -> Option<String> {
    let target = std::fs::read_link(path).ok()?;
    target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

fn read_text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn read_u64(path: &Path) -> u64 {
    read_text(path).trim().parse().unwrap_or(0)
}
