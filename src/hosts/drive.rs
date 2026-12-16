use std::fmt::Debug;
use std::path::Path;

const VOLUME_PARENTS: [&str; 4] = ["/Volumes/", "/media/", "/run/media/", "/mnt/"];

// The start of a device's name in /dev, as `df` and sysinfo give it
const DEVICE_PREFIXES: [&str; 10] = [
    "disk", "sd", "nvme", "mmcblk", "vd", "hd", "xvd", "dm-", "loop", "md",
];

/// A drive shown in the host view.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct Drive {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    pub kind: String,
    pub drive_type: String,
    pub is_removable: bool,
    pub total_space: u64,
    pub available_space: u64,
    // Not mounted, but shown so Mount (and on Linux, Erase) can be used
    pub unmounted: bool,
    // File system volume label ("USB STICK"), when known
    pub label: String,
}

impl Drive {
    pub fn display_name(&self) -> String {
        if self.name.is_empty() {
            self.drive_type.clone()
        } else {
            self.name.clone()
        }
    }

    /// Returns the device the drive is on, without /dev/ ("disk3s1s1", "sda1").
    pub fn device_id(&self) -> String {
        let device = self.name.trim_start_matches("/dev/");
        if !device.is_empty() {
            device.to_string()
        } else if !self.drive_type.is_empty() {
            self.drive_type.clone()
        } else {
            "Disk".to_string()
        }
    }

    /// Returns the kind of drive as the host view shows it ("Root SSD", "Removable HDD", "Home").
    pub fn type_description(&self) -> String {
        let drive_type = self.drive_type.trim();
        let kind = self.kind.trim();
        let kind = if kind.is_empty() || kind.starts_with("Unknown") {
            ""
        } else {
            kind
        };
        match (drive_type.is_empty(), kind.is_empty()) {
            (false, false) => format!("{drive_type} {kind}"),
            (false, true) => drive_type.to_string(),
            (true, false) => kind.to_string(),
            (true, true) => String::new(),
        }
    }

    /// Returns the drive's volume name ("Macintosh HD", "Backup"), or its device if it has none.
    pub fn volume_label(&self) -> String {
        // /Volumes/Backup, /media/kenny/USB, ... are named after the volume
        if VOLUME_PARENTS
            .iter()
            .any(|parent| self.mount_point.starts_with(parent))
        {
            if let Some(name) = Path::new(&self.mount_point).file_name() {
                let name = name.to_string_lossy();
                if !name.is_empty() {
                    return name.into_owned();
                }
            }
        }
        if self.drive_type == "Home" {
            return "Home".to_string();
        }
        // sysinfo gives local volumes their own names; df gives devices
        if !self.name.is_empty() && !looks_like_device(&self.name) {
            return self.name.clone();
        }
        // An unmounted stick has no mount folder; its label is the name Disk Utility shows
        let label = self.label.trim();
        if !label.is_empty() {
            return label.to_string();
        }
        self.device_id()
    }
}

/// Returns the kernel name of a device ("sdb1" from "/dev/sdb1" or "sdb1").
pub fn kernel_device_name(name: &str) -> &str {
    let name = name.trim();
    name.strip_prefix("/dev/").unwrap_or(name)
}

/// Returns whether two drives name the same device. "/dev/sdb1" and "sdb1" match;
/// a drive with no device name matches nothing, not even another without one.
pub fn same_device(a: &Drive, b: &Drive) -> bool {
    let left = kernel_device_name(&a.name);
    let right = kernel_device_name(&b.name);
    !left.is_empty() && left == right
}

/// Returns whether a drive name is a device ("/dev/sda1", "disk3s1s1") rather than a volume name.
pub fn looks_like_device(name: &str) -> bool {
    if name.starts_with("/dev/") {
        return true;
    }
    !name.contains(char::is_whitespace)
        && name.chars().any(|c| c.is_ascii_digit())
        && DEVICE_PREFIXES
            .iter()
            .any(|prefix| name.starts_with(prefix))
}
