//! Disk Utility's Erase for a removable volume: a new name, a format (exFAT, FAT32, ext4, NTFS)
//! and a scheme (keep the partition, or repartition the whole disk as GPT or MBR).
//!
//! Plans are worked out here without side effects, so they can be tested. Only `run_erase` runs
//! a program: the steps go to one `/bin/sh` run as root through pkexec, with every device and name quoted.
//!
//! Linux-only, removable volumes only. Refuses system volumes, volumes with an unknown device,
//! and whole-disk erases of a disk holding a system mount. The script re-checks the confirmed drive
//! before each step (`hosts::erase_identity`), so a stick swapped during the password prompt is never touched.
use crate::hosts::disk_actions::{
    canonical_node, device_path, is_system_mount, is_system_volume, missing_polkit_agent, on_path,
    pkexec_prefix, polkit_agent_hint, run_command, CommandOutcome, Platform, Tools,
};
use crate::hosts::drive::{kernel_device_name, Drive};
use crate::hosts::erase_identity::{
    identity_check_script, DeviceRoots, EraseIdentity, CHANGED_BEFORE_ERASE, CHANGED_DURING_ERASE,
    DRIVE_CHANGED_MARKER,
};
use std::fmt;
use std::time::Duration;

pub const ERASE_TIMEOUT: Duration = Duration::from_secs(30 * 60);
// Mounting the erased volume afterwards
const MOUNT_TIMEOUT: Duration = Duration::from_secs(60);
/// Why nothing was erased when the drive changed between confirming Erase and entering the password.
pub const DRIVE_CHANGED_WHILE_WAITING: &str =
    "The drive changed while waiting for your password. Nothing was erased.";
// Tenths of a second
const DEVICE_WAIT_TENTHS: u32 = 100;

// The file system the erased volume gets
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EraseFormat {
    ExFat,
    Fat32,
    Ext4,
    Ntfs,
}

impl EraseFormat {
    // In the order the sheet lists them: the ones that work everywhere first
    pub const ALL: [Self; 4] = [Self::ExFat, Self::Fat32, Self::Ext4, Self::Ntfs];

    pub fn label(self) -> &'static str {
        match self {
            Self::ExFat => "ExFAT",
            Self::Fat32 => "MS-DOS (FAT32)",
            Self::Ext4 => "ext4",
            Self::Ntfs => "NTFS",
        }
    }

    /// Returns where it works, for the sheet.
    pub fn description(self) -> &'static str {
        match self {
            Self::ExFat => {
                "Works with Windows, Mac and Linux, and most TVs, cameras and consoles made \
                 since about 2010. No 4 GB file limit."
            }
            Self::Fat32 => {
                "Works almost everywhere, old or new: computers, car stereos, printers, \
                 cameras. Files can be at most 4 GB."
            }
            Self::Ext4 => "For Linux only. Keeps Linux permissions and owners.",
            Self::Ntfs => "For Windows. Macs can read it but not write to it.",
        }
    }

    /// Returns the package that provides it, shown when none is installed.
    pub fn package(self) -> &'static str {
        match self {
            Self::ExFat => "exfatprogs",
            Self::Fat32 => "dosfstools",
            Self::Ext4 => "e2fsprogs",
            Self::Ntfs => "ntfs-3g",
        }
    }

    /// Returns the longest name the format keeps (FAT and ext4: bytes; exFAT and NTFS: UTF-16 units).
    pub fn max_name_length(self) -> usize {
        match self {
            Self::ExFat => 15,
            Self::Fat32 => 11,
            Self::Ext4 => 16,
            Self::Ntfs => 32,
        }
    }

    /// Returns a name for a volume left unnamed.
    fn default_name(self) -> &'static str {
        match self {
            Self::Fat32 => "UNTITLED",
            _ => "Untitled",
        }
    }

    /// Returns the MBR partition type: FAT32 (LBA), the exFAT / NTFS type, or Linux.
    pub fn mbr_type(self) -> &'static str {
        match self {
            Self::ExFat | Self::Ntfs => "7",
            Self::Fat32 => "c",
            Self::Ext4 => "83",
        }
    }

    /// Returns the name `/proc/mounts` uses for this file system.
    pub fn file_system_name(self) -> &'static str {
        match self {
            Self::ExFat => "exfat",
            Self::Fat32 => "vfat",
            Self::Ext4 => "ext4",
            Self::Ntfs => "ntfs",
        }
    }

    /// Returns the GPT partition type: Microsoft basic data, or Linux file system.
    pub fn gpt_type(self) -> &'static str {
        match self {
            Self::ExFat | Self::Fat32 | Self::Ntfs => "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7",
            Self::Ext4 => "0FC63DAF-8483-4772-8E79-3D69D8477DE4",
        }
    }
}

impl fmt::Display for EraseFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// What happens to the disk's partitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EraseScheme {
    // Reformats this volume only; the partition map and other partitions stay
    LeaveAsIs,
    // Erases the whole disk: GPT with one partition
    Gpt,
    // Erases the whole disk: MBR with one partition
    Mbr,
}

impl EraseScheme {
    pub const ALL: [Self; 3] = [Self::LeaveAsIs, Self::Mbr, Self::Gpt];

    pub fn label(self) -> &'static str {
        match self {
            Self::LeaveAsIs => "Leave As Is (this volume only)",
            Self::Gpt => "GUID Partition Map",
            Self::Mbr => "Master Boot Record",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::LeaveAsIs => {
                "Reformats only this volume. The disk\u{2019}s partition map and any other \
                 volumes on it are kept."
            }
            Self::Gpt => {
                "Erases the whole disk and gives it one volume. For computers made since \
                 about 2012."
            }
            Self::Mbr => {
                "Erases the whole disk and gives it one volume. Best for old computers, \
                 car stereos, TVs, cameras and game consoles."
            }
        }
    }

    pub fn whole_disk(self) -> bool {
        self != Self::LeaveAsIs
    }
}

impl fmt::Display for EraseScheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// The formatting and partitioning programs on this computer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EraseTools {
    // mkfs.exfat (exfatprogs; mkfs.vfat can't make exFAT)
    pub mkfs_exfat: bool,
    // mkfs.fat, or its older name mkfs.vfat (dosfstools)
    pub mkfs_fat: Option<&'static str>,
    pub mkfs_ext4: bool,
    // mkfs.ntfs (ntfs-3g / ntfsprogs)
    pub mkfs_ntfs: bool,
    // wipefs and sfdisk (util-linux), to start a whole disk over
    pub wipefs: bool,
    pub sfdisk: bool,
}

impl EraseTools {
    pub fn detect() -> Self {
        Self {
            mkfs_exfat: on_path("mkfs.exfat"),
            mkfs_fat: ["mkfs.fat", "mkfs.vfat"]
                .into_iter()
                .find(|program| on_path(program)),
            mkfs_ext4: on_path("mkfs.ext4"),
            mkfs_ntfs: on_path("mkfs.ntfs"),
            wipefs: on_path("wipefs"),
            sfdisk: on_path("sfdisk"),
        }
    }

    pub fn can_make(&self, format: EraseFormat) -> bool {
        match format {
            EraseFormat::ExFat => self.mkfs_exfat,
            EraseFormat::Fat32 => self.mkfs_fat.is_some(),
            EraseFormat::Ext4 => self.mkfs_ext4,
            EraseFormat::Ntfs => self.mkfs_ntfs,
        }
    }

    /// Returns every format the sheet lists, whether or not this computer can make it.
    pub fn formats(&self) -> Vec<EraseFormat> {
        EraseFormat::ALL.to_vec()
    }

    /// Returns the formats whose mkfs is installed (exFAT and FAT32 first).
    pub fn available_formats(&self) -> Vec<EraseFormat> {
        EraseFormat::ALL
            .into_iter()
            .filter(|format| self.can_make(*format))
            .collect()
    }

    /// Returns the schemes available; a new partition map needs wipefs and sfdisk.
    pub fn schemes(&self) -> Vec<EraseScheme> {
        EraseScheme::ALL
            .into_iter()
            .filter(|scheme| !scheme.whole_disk() || (self.wipefs && self.sfdisk))
            .collect()
    }
}

/// Returns the default format this computer can make: exFAT first, then FAT32, then the rest.
pub fn default_format(tools: &EraseTools) -> Option<EraseFormat> {
    tools.available_formats().into_iter().next()
}

/// What the user chose on the Erase sheet, and the drive it was confirmed for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EraseRequest {
    pub drive: Drive,
    pub name: String,
    pub format: EraseFormat,
    pub scheme: EraseScheme,
    // Read from sysfs when Erase is chosen (boxed: carried in messages and the confirm dialog)
    pub identity: Box<EraseIdentity>,
}

impl EraseRequest {
    /// Returns the name the volume will really get.
    pub fn volume_name(&self) -> String {
        volume_name(&self.name, self.format)
    }
}

/// Returns the name as the format can keep it, within its length limit (FAT: 11 characters, exFAT: 15,
/// ext4: 16 bytes, NTFS: 32). Unsupported characters are dropped; an empty name becomes "Untitled".
pub fn volume_name(name: &str, format: EraseFormat) -> String {
    let max = format.max_name_length();
    let mut kept = String::new();
    let mut length = 0;
    for c in name.trim().chars() {
        if c.is_control() {
            continue;
        }
        let c = match format {
            EraseFormat::Fat32 => {
                if !c.is_ascii() || "\"*/:<>?\\|+,.;=[]".contains(c) {
                    continue;
                }
                c.to_ascii_uppercase()
            }
            EraseFormat::ExFat | EraseFormat::Ntfs => {
                if "\"*/:<>?\\|".contains(c) {
                    continue;
                }
                c
            }
            EraseFormat::Ext4 => c,
        };
        let size = match format {
            EraseFormat::Fat32 | EraseFormat::Ext4 => c.len_utf8(),
            EraseFormat::ExFat | EraseFormat::Ntfs => c.len_utf16(),
        };
        if length + size > max {
            break;
        }
        length += size;
        kept.push(c);
    }
    let kept = kept.trim().to_string();
    if kept.is_empty() {
        format.default_name().to_string()
    } else {
        kept
    }
}

/// Returns the disk a partition is on (/dev/sdb for /dev/sdb1, /dev/nvme0n1 for /dev/nvme0n1p1, ...).
/// A whole disk is its own disk. `None` for anything else (device-mapper, RAID, optical drives).
pub fn parent_disk(device: &str) -> Option<String> {
    let name = device.strip_prefix("/dev/")?;
    if name.is_empty() || name.contains('/') {
        return None;
    }
    // nvme0n1p1, mmcblk0p1, loop0p1, nbd0p1: the disk, then pN
    for prefix in ["nvme", "mmcblk", "loop", "nbd"] {
        if let Some(rest) = name.strip_prefix(prefix) {
            let disk_len = match rest.find('p') {
                Some(p) => {
                    let (disk, partition) = rest.split_at(p);
                    let digits = &partition[1..];
                    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
                        return None;
                    }
                    prefix.len() + disk.len()
                }
                None => name.len(),
            };
            let disk = &name[..disk_len];
            let shape_ok = if prefix == "nvme" {
                // nvme<controller>n<namespace>
                disk[4..]
                    .split_once('n')
                    .is_some_and(|(controller, namespace)| {
                        all_digits(controller) && all_digits(namespace)
                    })
            } else {
                all_digits(&disk[prefix.len()..])
            };
            return shape_ok.then(|| format!("/dev/{disk}"));
        }
    }
    // sdb1, vdb2, hda1, xvdb1: letters, then the partition number
    for prefix in ["sd", "vd", "hd", "xvd"] {
        if let Some(rest) = name.strip_prefix(prefix) {
            let letters = rest
                .find(|c: char| !c.is_ascii_lowercase())
                .unwrap_or(rest.len());
            if letters == 0 || !all_digits_or_empty(&rest[letters..]) {
                return None;
            }
            return Some(format!("/dev/{prefix}{}", &rest[..letters]));
        }
    }
    None
}

fn all_digits(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

fn all_digits_or_empty(text: &str) -> bool {
    text.chars().all(|c| c.is_ascii_digit())
}

/// Returns the device that gets the new file system: this partition, or partition 1 if the whole disk is repartitioned.
pub fn formatted_device(drive: &Drive, scheme: EraseScheme) -> Option<String> {
    let device = device_path(drive)?;
    let disk = parent_disk(&device)?;
    if scheme.whole_disk() {
        Some(partition_device(&disk, 1))
    } else {
        Some(device)
    }
}

/// Returns where `device` is mounted, from `/proc/mounts` text. A by-uuid or by-label source counts if it resolves to that node.
pub fn mount_point_of(device: &str, mounts: &str) -> Option<String> {
    let want = canonical_node(device);
    parse_mounts(mounts).into_iter().find_map(|mount| {
        let source = canonical_node(&mount.source);
        (source == want || mount.source == device).then_some(mount.mount_point)
    })
}

/// Returns the mount folder named in udisks output, such as `Mounted /dev/sda1 at /run/media/kenny/MOVIE.`
/// or ``already mounted at `/run/media/kenny/MOVIE'.``.
pub fn udisks_mount_point(output: &str) -> Option<String> {
    let folded = output.to_ascii_lowercase();
    let idx = folded.rfind(" at ")?;
    if !folded[..idx].contains("mount") {
        return None;
    }
    let raw = output[idx + 4..].trim_start();
    let raw = raw.trim_start_matches(['`', '\'', '"']);
    let end = raw.find(['`', '\'', '"', '\n']).unwrap_or(raw.len());
    let path = raw[..end].trim().trim_end_matches(['.', ',']);
    path.starts_with('/').then(|| path.to_string())
}

/// Returns the disk's partition `number`: sdb + 1 is sdb1, nvme0n1 + 1 is nvme0n1p1.
pub fn partition_device(disk: &str, number: u32) -> String {
    if disk.ends_with(|c: char| c.is_ascii_digit()) {
        format!("{disk}p{number}")
    } else {
        format!("{disk}{number}")
    }
}

/// A mounted file system, from /proc/mounts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    pub source: String,
    pub mount_point: String,
}

/// Reads /proc/mounts (spaces in mount points are escaped as \040).
pub fn parse_mounts(text: &str) -> Vec<Mount> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let source = fields.next()?;
            let mount_point = fields.next()?;
            Some(Mount {
                source: unescape_mount(source),
                mount_point: unescape_mount(mount_point),
            })
        })
        .collect()
}

fn unescape_mount(field: &str) -> String {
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

/// One step of an erase, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EraseStep {
    // Unmounts this mount point, never forced. `device` lets udisks drop the old folder.
    Unmount {
        device: String,
        mount_point: String,
    },

    Wipe(String),
    // Writes a new partition map ("dos" or "gpt") with one partition of `partition_type`
    Partition {
        disk: String,
        table: &'static str,
        partition_type: &'static str,
    },

    WaitForDevice(String),

    Format(Vec<String>),
    // Flushes writes before the stick can be pulled
    Sync,
}

/// The steps of an erase, and what they make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErasePlan {
    // The device that gets the new file system
    pub target: String,
    // The disk it is on
    pub disk: String,
    // The name it gets (as the format keeps it)
    pub name: String,
    pub steps: Vec<EraseStep>,
    // The drive the steps are for, checked before each one
    pub identity: EraseIdentity,
}

/// Returns whether Erase is offered for `drive`: a listed, removable, non-system Linux volume whose device is known.
pub fn can_erase(platform: Platform, drive: &Drive) -> bool {
    platform.supports_volume_mount_actions()
        && drive.is_removable
        && !is_system_drive(drive)
        && device_path(drive)
            .and_then(|device| parent_disk(&device))
            .is_some()
}

/// Returns whether the volume is one the system runs from. A volume with no mount point is judged by its type alone.
fn is_system_drive(drive: &Drive) -> bool {
    if drive.mount_point.trim().is_empty() {
        matches!(drive.drive_type.as_str(), "Root" | "Boot" | "Home")
    } else {
        is_system_volume(drive)
    }
}

/// Returns the steps that erase the volume as requested. `mounts` is /proc/mounts.
pub fn plan_erase(
    request: &EraseRequest,
    tools: &EraseTools,
    mounts: &str,
) -> Result<ErasePlan, String> {
    plan_erase_on(Platform::current(), request, tools, mounts)
}

/// Returns `plan_erase` as it would be on `platform`.
pub fn plan_erase_on(
    platform: Platform,
    request: &EraseRequest,
    tools: &EraseTools,
    mounts: &str,
) -> Result<ErasePlan, String> {
    let drive = &request.drive;
    let label = drive.volume_label();
    if !platform.supports_volume_mount_actions() {
        return Err("Erase is only available on Linux; use Disk Utility on a Mac.".to_string());
    }
    if is_system_drive(drive) {
        return Err(format!(
            "\u{201c}{label}\u{201d} is a system volume, so it can\u{2019}t be erased."
        ));
    }
    if !drive.is_removable {
        return Err(format!(
            "\u{201c}{label}\u{201d} isn\u{2019}t a removable disk. Fyndyr only erases USB \
             sticks and memory cards."
        ));
    }
    let device = device_path(drive).ok_or_else(|| {
        format!("Fyndyr doesn\u{2019}t know the device of \u{201c}{label}\u{201d}.")
    })?;
    let disk = parent_disk(&device).ok_or_else(|| {
        format!("Fyndyr can\u{2019}t tell which disk {device} is on, so it won\u{2019}t erase it.")
    })?;
    if !identity_names(&request.identity, &device, &disk) {
        return Err(format!(
            "Fyndyr hasn\u{2019}t checked which drive {device} is, so it won\u{2019}t erase it."
        ));
    }
    if !tools.can_make(request.format) {
        return Err(format!(
            "{} volumes can\u{2019}t be made here: install {}.",
            request.format.label(),
            request.format.package()
        ));
    }
    if request.scheme.whole_disk() && !(tools.wipefs && tools.sfdisk) {
        return Err(
            "A new partition map needs wipefs and sfdisk (util-linux); choose Leave As Is."
                .to_string(),
        );
    }

    let mounts = parse_mounts(mounts);
    let on_disk =
        |source: &str| source == disk || parent_disk(source).as_deref() == Some(disk.as_str());
    // A disk the system runs from is never wiped whole, and the volume must not be a system mount
    let in_scope = |mount: &&Mount| {
        if request.scheme.whole_disk() {
            on_disk(&mount.source)
        } else {
            mount.source == device
        }
    };
    if let Some(system) = mounts
        .iter()
        .filter(in_scope)
        .find(|mount| is_system_mount(&mount.mount_point))
    {
        return Err(format!(
            "{} holds the system\u{2019}s {} volume, so it can\u{2019}t be erased.",
            if request.scheme.whole_disk() {
                &disk
            } else {
                &device
            },
            system.mount_point
        ));
    }

    let name = request.volume_name();
    let target = if request.scheme.whole_disk() {
        partition_device(&disk, 1)
    } else {
        device.clone()
    };

    // Unmounts newest mounts first (/proc/mounts lists them last).
    // Asks udisks by device, then folder, so it doesn't keep the old path as mounted.
    let mut unmounts: Vec<&Mount> = mounts.iter().filter(in_scope).collect();
    unmounts.reverse();
    let mut steps: Vec<EraseStep> = unmounts
        .into_iter()
        .map(|mount| EraseStep::Unmount {
            device: mount.source.clone(),
            mount_point: mount.mount_point.clone(),
        })
        .collect();

    match request.scheme {
        EraseScheme::LeaveAsIs => {
            if tools.wipefs {
                steps.push(EraseStep::Wipe(device.clone()));
            }
        }
        EraseScheme::Gpt | EraseScheme::Mbr => {
            steps.push(EraseStep::Wipe(disk.clone()));
            steps.push(EraseStep::Partition {
                disk: disk.clone(),
                table: if request.scheme == EraseScheme::Gpt {
                    "gpt"
                } else {
                    "dos"
                },
                partition_type: if request.scheme == EraseScheme::Gpt {
                    request.format.gpt_type()
                } else {
                    request.format.mbr_type()
                },
            });
            steps.push(EraseStep::WaitForDevice(target.clone()));
            steps.push(EraseStep::Wipe(target.clone()));
        }
    }

    let whole_device = target == disk;
    steps.push(EraseStep::Format(mkfs_command(
        request.format,
        tools,
        &name,
        &target,
        whole_device,
    )));
    steps.push(EraseStep::Sync);

    Ok(ErasePlan {
        target,
        disk,
        name,
        steps,
        identity: (*request.identity).clone(),
    })
}

/// Returns whether `identity` was read for `device` on `disk`.
fn identity_names(identity: &EraseIdentity, device: &str, disk: &str) -> bool {
    let volume = identity.volume.as_ref().map(|volume| volume.name.as_str());
    identity.disk.name == kernel_device_name(disk)
        && if device == disk {
            volume.is_none()
        } else {
            volume == Some(kernel_device_name(device))
        }
}

/// Returns the mkfs command that makes `format` on `device`, named `name`.
fn mkfs_command(
    format: EraseFormat,
    tools: &EraseTools,
    name: &str,
    device: &str,
    whole_device: bool,
) -> Vec<String> {
    let mut command: Vec<&str> = match format {
        EraseFormat::ExFat => vec!["mkfs.exfat", "-L", name],
        EraseFormat::Fat32 => {
            let mut command = vec![tools.mkfs_fat.unwrap_or("mkfs.fat"), "-F", "32", "-n", name];
            if whole_device {
                command.push("-I");
            }
            command
        }
        EraseFormat::Ext4 => {
            let mut command = vec!["mkfs.ext4", "-L", name];
            if whole_device {
                // mke2fs would ask before using a whole disk
                command.push("-F");
            }
            command
        }
        EraseFormat::Ntfs => {
            let mut command = vec!["mkfs.ntfs", "--quick", "--label", name];
            if whole_device {
                command.push("--force");
            }
            command
        }
    };
    command.push(device);
    command.into_iter().map(str::to_string).collect()
}

/// Quotes a string for /bin/sh with single quotes.
pub fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn quote_all(argv: &[String]) -> String {
    argv.iter()
        .map(|arg| shell_quote(arg))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Returns the steps as one /bin/sh script that stops at the first failure.
///
/// Checks that the drive is still the confirmed one at the start and before every step that unmounts or writes.
/// Device names are never looked up again after a check.
pub fn erase_script(plan: &ErasePlan) -> String {
    let mut script = String::from("set -e\n");
    script.push_str(&identity_check_script(
        &plan.identity,
        &DeviceRoots::default(),
    ));
    script.push_str(&format!("fyndyr_stage={CHANGED_DURING_ERASE}\n"));
    let new_map = plan.steps.iter().any(is_partition);
    let mut partitioned = false;
    for step in &plan.steps {
        let check = match step {
            EraseStep::WaitForDevice(_) | EraseStep::Sync => None,
            _ if partitioned => Some(format!(
                "fyndyr_disk\nfyndyr_partition {}",
                shell_quote(kernel_device_name(&plan.target))
            )),

            _ if new_map => Some("fyndyr_disk".to_string()),
            _ => Some("fyndyr_disk\nfyndyr_volume".to_string()),
        };
        if let Some(check) = check {
            script.push_str(&check);
            script.push('\n');
        }
        partitioned |= is_partition(step);
        let line = match step {
            EraseStep::Unmount {
                device,
                mount_point,
            } => format!(
                "if command -v udisksctl >/dev/null 2>&1; then udisksctl unmount -b {device} || umount {mount}; else umount {mount}; fi",
                device = shell_quote(device),
                mount = shell_quote(mount_point),
            ),
            EraseStep::Wipe(device) => format!("wipefs -a {}", shell_quote(device)),
            EraseStep::Partition {
                disk,
                table,
                partition_type,
            } => format!(
                "printf 'label: %s\\n,,%s\\n' {} {} | sfdisk --wipe always --wipe-partitions always {}",
                shell_quote(table),
                shell_quote(partition_type),
                shell_quote(disk)
            ),
            EraseStep::WaitForDevice(device) => format!(
                "udevadm settle 2>/dev/null || true\n\
                 i=0; while [ ! -b {device} ]; do i=$((i+1)); \
                 if [ \"$i\" -gt {DEVICE_WAIT_TENTHS} ]; then echo {missing} >&2; exit 1; fi; \
                 sleep 0.1; done",
                device = shell_quote(device),
                missing = shell_quote(&format!("{device} didn't appear after partitioning")),
            ),
            EraseStep::Format(argv) => quote_all(argv),
            EraseStep::Sync => "sync".to_string(),
        };
        script.push_str(&line);
        script.push('\n');
    }
    // udisks doesn't see the new file system until udev has processed it, so the mount below could miss it
    script.push_str(&format!(
        "udevadm trigger --settle -c change -s block {} >/dev/null 2>&1 || true\n",
        shell_quote(&plan.target)
    ));
    script
}

fn is_partition(step: &EraseStep) -> bool {
    matches!(step, EraseStep::Partition { .. })
}

/// Returns the command that runs the script as root: one pkexec, so one password for every step.
/// In a graphical session it uses the polkit dialog; sudo -n never waits on a terminal.
pub fn erase_command(plan: &ErasePlan, tools: Tools) -> Result<Vec<String>, String> {
    let shell = ["/bin/sh".to_string(), "-c".to_string(), erase_script(plan)];
    let prefix: Vec<String> = if tools.root {
        Vec::new()
    } else if tools.pkexec {
        pkexec_prefix(tools.graphical)
            .into_iter()
            .map(str::to_string)
            .collect()
    } else if tools.sudo {
        vec!["sudo".to_string(), "-n".to_string()]
    } else {
        return Err(
            "Erasing needs an administrator password, and neither pkexec (polkit) nor sudo \
             is installed."
                .to_string(),
        );
    };
    Ok(prefix.into_iter().chain(shell).collect())
}

/// Erases, then mounts the new volume when udisks can do it without a password.
/// The mount runs as the user, so it lands in their `/run/media` folder and is writable by them.
/// A stale "already mounted" answer is cleared and retried once. Fails if the erase couldn't be started.
pub fn run_erase(command: &[String], target: &str, tools: Tools) -> Result<CommandOutcome, String> {
    let mut outcome = run_command(command, ERASE_TIMEOUT)?;
    if outcome.succeeded() && tools.udisksctl {
        let _ = run_command(
            &["udevadm".to_string(), "settle".to_string()],
            Duration::from_secs(30),
        );
        match mount_with_udisks(target) {
            Ok(mounted) => {
                if let Some(path) = confirmed_mount_path(target, &mounted) {
                    note_mount(&mut outcome, &path);
                } else if !mounted.succeeded() {
                    tracing::info!("erased {target} wasn't mounted: {mounted:?}");
                }
            }
            Err(err) => tracing::info!("erased {target} wasn't mounted: {err}"),
        }
    }
    Ok(outcome)
}

/// Mounts `device` with udisks. If udisks reports it mounted but the kernel has no such mount, unmounts and retries once.
pub fn mount_with_udisks(device: &str) -> Result<CommandOutcome, String> {
    let mount = ["udisksctl", "mount", "-b", device].map(str::to_string);
    let mounted = run_command(&mount, MOUNT_TIMEOUT)?;
    if confirmed_mount_path(device, &mounted).is_some() {
        return Ok(mounted);
    }
    if !mounted
        .output
        .to_ascii_lowercase()
        .contains("already mounted")
    {
        return Ok(mounted);
    }
    tracing::info!("clearing a stale mount of {device} before mounting it again");
    let unmount = ["udisksctl", "unmount", "-b", device].map(str::to_string);
    let _ = run_command(&unmount, MOUNT_TIMEOUT);
    let _ = run_command(
        &["udevadm".to_string(), "settle".to_string()],
        Duration::from_secs(30),
    );
    run_command(&mount, MOUNT_TIMEOUT)
}

/// Returns where `device` is mounted, if the kernel's mount table agrees with udisks.
fn confirmed_mount_path(device: &str, outcome: &CommandOutcome) -> Option<String> {
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    let from_udisks = udisks_mount_point(&outcome.output);
    if mounts.is_empty() {
        return outcome.succeeded().then_some(from_udisks).flatten();
    }
    if let Some(path) = mount_point_of(device, &mounts) {
        return Some(path);
    }
    from_udisks.filter(|path| mount_point_listed(path, &mounts))
}

fn mount_point_listed(path: &str, mounts: &str) -> bool {
    parse_mounts(mounts)
        .iter()
        .any(|mount| mount.mount_point == path)
}

fn note_mount(outcome: &mut CommandOutcome, path: &str) {
    if !outcome.output.is_empty() && !outcome.output.ends_with('\n') {
        outcome.output.push('\n');
    }
    outcome.output.push_str("Mounted at ");
    outcome.output.push_str(path);
    outcome.output.push('\n');
}

/// Returns why an erase failed, in words.
pub fn describe_erase_failure(label: &str, outcome: &CommandOutcome) -> String {
    let output = outcome.output.to_ascii_lowercase();
    if outcome.code.is_none() {
        return format!("Erasing \u{201c}{label}\u{201d} didn\u{2019}t finish in time.");
    }
    if outcome.output.contains(DRIVE_CHANGED_MARKER) {
        if outcome.code == Some(CHANGED_BEFORE_ERASE) {
            return DRIVE_CHANGED_WHILE_WAITING.to_string();
        }
        if outcome.code == Some(CHANGED_DURING_ERASE) {
            return "The drive changed while it was being erased, so Fyndyr stopped before \
                    touching another drive. The drive may be partly erased."
                .to_string();
        }
    }
    if missing_polkit_agent(&output) {
        return polkit_agent_hint().to_string();
    }
    if matches!(outcome.code, Some(126 | 127)) && !output.contains("not found") {
        return "The administrator password was cancelled, so nothing was erased.".to_string();
    }
    if output.contains("not authorized")
        || output.contains("a password is required")
        || output.contains("permission denied")
        || output.contains("must be superuser")
    {
        return "Erasing needs an administrator password, and none was given.".to_string();
    }
    if output.contains("busy") || output.contains("in use") {
        return format!(
            "\u{201c}{label}\u{201d} is in use. Close the files and windows open on it, \
             then try again."
        );
    }
    outcome
        .output
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("It stopped with exit code {}.", outcome.code.unwrap_or(-1)))
}
