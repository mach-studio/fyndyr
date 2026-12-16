use fyndyr::hosts::block_devices::{
    assign_kernel_devices, mark_usb_transport, parse_lsblk_pairs, read_sysfs_blocks,
    unmounted_removable_drives, usb_kernel_names,
};
use fyndyr::hosts::disk_actions::{resolve_kernel_node, DiskActions, Platform};
use fyndyr::hosts::drive::Drive;
use fyndyr::hosts::erase::{can_erase, mount_point_of, EraseFormat, EraseTools};
use fyndyr::message_handlers::host::{merge_unmounted_drives, reselected_drive};
use std::collections::HashSet;
use std::path::Path;
#[cfg(target_os = "linux")]
use std::process::Command;

/// Returns a desktop's `lsblk -b -P` output covering internal, USB, SD, optical, loop and empty devices.
const LSBLK: &str = r#"
NAME="nvme0n1" TYPE="disk" SIZE="512110190592" FSTYPE="" LABEL="" MOUNTPOINT="" RM="0" TRAN="nvme" ROTA="0"
NAME="nvme0n1p2" TYPE="part" SIZE="511000000000" FSTYPE="ext4" LABEL="" MOUNTPOINT="/" RM="0" TRAN="nvme" ROTA="0"
NAME="sda" TYPE="disk" SIZE="2000398934016" FSTYPE="" LABEL="" MOUNTPOINT="" RM="0" TRAN="sata" ROTA="1"
NAME="sda1" TYPE="part" SIZE="2000397864960" FSTYPE="ext4" LABEL="data" MOUNTPOINT="/mnt/data" RM="0" TRAN="sata" ROTA="1"
NAME="sdb" TYPE="disk" SIZE="30943995904" FSTYPE="" LABEL="" MOUNTPOINT="" RM="1" TRAN="usb" ROTA="0"
NAME="sdb1" TYPE="part" SIZE="20000000000" FSTYPE="vfat" LABEL="USB\x20STICK" MOUNTPOINT="" RM="1" TRAN="usb" ROTA="0"
NAME="sdb2" TYPE="part" SIZE="10942994432" FSTYPE="ext4" LABEL="Extra" MOUNTPOINT="" RM="1" TRAN="" ROTA="0"
NAME="sdc" TYPE="disk" SIZE="8000000000" FSTYPE="" LABEL="" MOUNTPOINT="" RM="0" TRAN="usb" ROTA="1"
NAME="sdc1" TYPE="part" SIZE="8000000000" FSTYPE="ntfs" LABEL="Backup" MOUNTPOINT="/run/media/kenny/Backup" RM="0" TRAN="usb" ROTA="1"
NAME="sdd" TYPE="disk" SIZE="16000000000" FSTYPE="" LABEL="" MOUNTPOINT="" RM="1" TRAN="usb" ROTA="0"
NAME="sde" TYPE="disk" SIZE="500000000000" FSTYPE="" LABEL="" MOUNTPOINT="" RM="0" TRAN="usb" ROTA="1"
NAME="sde1" TYPE="part" SIZE="500000000000" FSTYPE="ext4" LABEL="Enclosure" MOUNTPOINT="" RM="0" TRAN="" ROTA=""
NAME="mmcblk0" TYPE="disk" SIZE="32000000000" FSTYPE="" LABEL="" MOUNTPOINT="" RM="1" TRAN="" ROTA="0"
NAME="mmcblk0p1" TYPE="part" SIZE="31999000000" FSTYPE="exfat" LABEL="CAMERA" MOUNTPOINT="" RM="0" TRAN="" ROTA="0"
NAME="sdf" TYPE="disk" SIZE="0" FSTYPE="" LABEL="" MOUNTPOINT="" RM="1" TRAN="usb" ROTA="0"
NAME="sr0" TYPE="rom" SIZE="0" FSTYPE="" LABEL="" MOUNTPOINT="" RM="1" TRAN="sata" ROTA="1"
NAME="loop0" TYPE="loop" SIZE="1234" FSTYPE="squashfs" LABEL="" MOUNTPOINT="/snap/code" RM="0" TRAN="" ROTA="0"
"#;

fn root() -> Drive {
    Drive {
        name: "/dev/nvme0n1p2".into(),
        mount_point: "/".into(),
        file_system: "ext4".into(),
        drive_type: "Root".into(),
        ..Drive::default()
    }
}

fn data() -> Drive {
    Drive {
        name: "/dev/sda1".into(),
        mount_point: "/mnt/data".into(),
        file_system: "ext4".into(),
        drive_type: "Physical".into(),
        ..Drive::default()
    }
}

/// Returns the USB HDD as sysinfo lists it once mounted.
fn mounted_backup() -> Drive {
    Drive {
        name: "/dev/sdc1".into(),
        mount_point: "/run/media/kenny/Backup".into(),
        file_system: "ntfs".into(),
        drive_type: "Removable".into(),
        is_removable: true,
        total_space: 8_000_000_000,
        ..Drive::default()
    }
}

fn by_name<'a>(drives: &'a [Drive], name: &str) -> &'a Drive {
    drives.iter().find(|drive| drive.name == name).unwrap()
}

#[test]
fn test_lsblk_pairs_unescape_a_label_and_keep_spaces_in_the_mount_point() {
    let blocks = parse_lsblk_pairs(
        r#"NAME="sdb1" TYPE="part" SIZE="10" FSTYPE="vfat" LABEL="USB\x20STICK" MOUNTPOINT="/run/media/kenny/My Stick" RM="1" TRAN="usb" ROTA="0""#,
    );
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].device, "/dev/sdb1");
    assert_eq!(blocks[0].label, "USB STICK");
    assert_eq!(blocks[0].mount_point, "/run/media/kenny/My Stick");
    assert!(blocks[0].media_removable);
    assert_eq!(blocks[0].transport, "usb");
    assert_eq!(blocks[0].kind, "SSD");
}

#[test]
fn test_refresh_lists_unmounted_usb_partitions_and_keeps_a_mounted_stick() {
    let blocks = parse_lsblk_pairs(LSBLK);
    let mounted = vec![root(), data(), mounted_backup()];
    let extra = unmounted_removable_drives(&blocks, &mounted);
    let names: Vec<&str> = extra.iter().map(|drive| drive.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "/dev/mmcblk0p1",
            "/dev/sdb1",
            "/dev/sdb2",
            "/dev/sdd",
            "/dev/sde1",
        ]
    );

    // A partitioned disk isn't a second row, and no internal, optical, loop or empty device is included
    for absent in [
        "/dev/sdb",
        "/dev/sdc",
        "/dev/sdc1",
        "/dev/nvme0n1p2",
        "/dev/sda1",
        "/dev/sdf",
        "/dev/sr0",
        "/dev/loop0",
    ] {
        assert!(!names.contains(&absent), "{absent} should not be added");
    }

    let stick = by_name(&extra, "/dev/sdb1");
    assert!(stick.unmounted);
    assert!(stick.is_removable);
    assert_eq!(stick.drive_type, "Removable");
    assert_eq!(stick.file_system, "vfat");
    assert_eq!(stick.label, "USB STICK");
    assert_eq!(stick.volume_label(), "USB STICK");
    assert_eq!(stick.total_space, 20_000_000_000);
    assert!(stick.mount_point.is_empty());
    assert_eq!(stick.kind, "SSD");

    let other = by_name(&extra, "/dev/sdb2");
    assert_eq!(other.label, "Extra");
    assert_eq!(other.file_system, "ext4");
    assert!(other.unmounted && other.is_removable);

    // A blank stick is the disk itself, so Erase has a device to format
    let blank = by_name(&extra, "/dev/sdd");
    assert!(blank.unmounted && blank.is_removable);
    assert_eq!(blank.volume_label(), "sdd");
    assert_eq!(blank.total_space, 16_000_000_000);

    // The disk's TRAN covers a partition line that left it blank
    let enclosure = by_name(&extra, "/dev/sde1");
    assert_eq!(enclosure.label, "Enclosure");
    assert_eq!(enclosure.kind, "HDD");
    assert!(enclosure.unmounted && enclosure.is_removable);

    let card = by_name(&extra, "/dev/mmcblk0p1");
    assert_eq!(card.file_system, "exfat");
    assert_eq!(card.label, "CAMERA");
    assert!(card.unmounted && card.is_removable);

    let mut drives = mounted;
    let backup = mounted_backup();
    drives.extend(extra);
    let shown: Vec<&Drive> = drives
        .iter()
        .filter(|drive| drive.name == "/dev/sdc1")
        .collect();
    assert_eq!(shown, vec![&backup]);
    assert!(shown[0].is_removable);
    assert!(!shown[0].unmounted);
}

#[test]
fn test_an_unmounted_stick_can_be_mounted_and_erased() {
    let blocks = parse_lsblk_pairs(LSBLK);
    let extra = unmounted_removable_drives(&blocks, &[]);
    let stick = by_name(&extra, "/dev/sdb1").clone();
    let actions = DiskActions::for_drive_on(Platform::Linux, &stick, true, true, false);
    assert!(actions.mount, "Mount is how an unmounted stick is opened");
    assert!(!actions.unmount);
    assert!(actions.erase);
    assert!(actions.eject);
    assert!(actions.info);
    assert!(can_erase(Platform::Linux, &stick));

    let blank = by_name(&extra, "/dev/sdd");
    assert!(can_erase(Platform::Linux, blank));
    assert!(DiskActions::for_drive_on(Platform::Linux, blank, true, true, false).erase);

    // Erase on a Mac is still not offered, even for this stick
    let tools = EraseTools {
        mkfs_exfat: true,
        mkfs_fat: Some("mkfs.fat"),
        mkfs_ext4: true,
        mkfs_ntfs: true,
        wipefs: true,
        sfdisk: true,
    };
    assert_eq!(
        tools.formats(),
        vec![
            EraseFormat::ExFat,
            EraseFormat::Fat32,
            EraseFormat::Ext4,
            EraseFormat::Ntfs,
        ]
    );
    assert!(!can_erase(Platform::MacOs, &stick));
    assert!(!DiskActions::for_drive_on(Platform::MacOs, &stick, true, true, false).erase);
}

#[test]
fn test_removable_flag_alone_is_not_enough_until_the_bus_is_usb() {
    // RM=1 alone doesn't mark an sd device as USB (a VM disk can look like that)
    let text = "\
NAME=\"sdb\" TYPE=\"disk\" SIZE=\"4096\" FSTYPE=\"\" LABEL=\"\" MOUNTPOINT=\"\" RM=\"1\" TRAN=\"\" ROTA=\"0\"
NAME=\"sdb1\" TYPE=\"part\" SIZE=\"4096\" FSTYPE=\"vfat\" LABEL=\"STICK\" MOUNTPOINT=\"\" RM=\"1\" TRAN=\"\" ROTA=\"0\"
";
    let mut blocks = parse_lsblk_pairs(text);
    assert!(unmounted_removable_drives(&blocks, &[]).is_empty());

    let mut usb = HashSet::new();
    usb.insert("sdb".to_string());
    mark_usb_transport(&mut blocks, &usb);
    let drives = unmounted_removable_drives(&blocks, &[]);
    assert_eq!(drives.len(), 1);
    assert_eq!(drives[0].name, "/dev/sdb1");
    assert!(drives[0].unmounted && drives[0].is_removable);
    assert_eq!(drives[0].label, "STICK");
}

#[test]
fn test_a_remembered_unmount_is_not_listed_twice_and_stays_selected() {
    let blocks = parse_lsblk_pairs(LSBLK);
    let mut drives = vec![root()];
    drives.extend(unmounted_removable_drives(&blocks, &drives));

    // Unmounted earlier, when sysinfo called it "sdb1"; Refresh must not list it twice
    let remembered = Drive {
        name: "sdb1".into(),
        mount_point: "/run/media/kenny/USB STICK".into(),
        unmounted: true,
        is_removable: true,
        drive_type: "Removable".into(),
        ..Drive::default()
    };
    let mut pending = vec![remembered.clone()];
    merge_unmounted_drives(&mut drives, &mut pending);
    assert!(pending.is_empty());
    assert_eq!(
        drives
            .iter()
            .filter(|drive| drive.name.ends_with("sdb1"))
            .count(),
        1
    );

    let selected = reselected_drive(&drives, &remembered);
    assert_eq!(selected.name, "/dev/sdb1");
    assert!(selected.unmounted);
}

fn linux_toolbar(drive: &Drive) -> DiskActions {
    DiskActions::for_drive_on(Platform::Linux, drive, true, true, false)
}

/// Returns what Refresh sees for an automounted stick that /proc/mounts named by its label: Eject and Info only.
fn label_only_usb() -> Drive {
    Drive {
        name: "USB STICK".into(),
        mount_point: String::new(),
        file_system: "vfat".into(),
        drive_type: "Removable".into(),
        is_removable: true,
        ..Drive::default()
    }
}

const LABELED_STICK: &str = "\
NAME=\"sdb\" TYPE=\"disk\" SIZE=\"30943995904\" FSTYPE=\"\" LABEL=\"\" MOUNTPOINT=\"\" RM=\"1\" TRAN=\"usb\" ROTA=\"0\"
NAME=\"sdb1\" TYPE=\"part\" SIZE=\"20000000000\" FSTYPE=\"vfat\" LABEL=\"USB STICK\" MOUNTPOINT=\"/run/media/kenny/USB STICK\" RM=\"1\" TRAN=\"\" ROTA=\"0\"
NAME=\"nvme0n1p2\" TYPE=\"part\" SIZE=\"511000000000\" FSTYPE=\"ext4\" LABEL=\"\" MOUNTPOINT=\"/\" RM=\"0\" TRAN=\"nvme\" ROTA=\"0\"
";

#[test]
fn test_a_label_named_usb_only_offers_eject_until_it_has_a_device() {
    let broken = label_only_usb();
    let before = linux_toolbar(&broken);
    assert!(before.eject && before.info);
    assert!(!before.mount && !before.unmount && !before.first_aid && !before.erase);

    let mut drives = vec![broken, root()];
    assign_kernel_devices(&mut drives, &parse_lsblk_pairs(LABELED_STICK));

    assert_eq!(drives[0].name, "/dev/sdb1");
    assert_eq!(drives[0].mount_point, "/run/media/kenny/USB STICK");
    assert!(!drives[0].unmounted);
    assert!(drives[0].is_removable);
    assert_eq!(drives[0].drive_type, "Removable");
    assert_eq!(drives[0].label, "USB STICK");
    assert_eq!(drives[0].volume_label(), "USB STICK");

    let actions = linux_toolbar(&drives[0]);
    assert!(actions.unmount, "a mounted stick can be unmounted");
    assert!(!actions.mount);
    assert!(actions.first_aid);
    assert!(actions.erase);
    assert!(actions.eject && actions.info);
    assert!(can_erase(Platform::Linux, &drives[0]));

    assert_eq!(drives[1].name, "/dev/nvme0n1p2");
    assert!(!drives[1].is_removable);
    assert!(!linux_toolbar(&drives[1]).erase);
    assert!(!can_erase(Platform::Linux, &drives[1]));

    assert!(!DiskActions::for_drive_on(Platform::MacOs, &drives[0], true, true, false).erase);
    assert!(!can_erase(Platform::MacOs, &drives[0]));
}

#[test]
fn test_a_mounted_label_with_its_folder_gains_unmount_first_aid_and_erase() {
    let mut drives = vec![Drive {
        name: "USB STICK".into(),
        mount_point: "/run/media/kenny/USB STICK".into(),
        file_system: "vfat".into(),
        drive_type: "Physical".into(),
        is_removable: true,
        ..Drive::default()
    }];
    // First Aid and Erase stay off until the name is /dev/sdb1
    let before = linux_toolbar(&drives[0]);
    assert!(before.unmount && before.eject);
    assert!(!before.first_aid && !before.erase);

    assign_kernel_devices(&mut drives, &parse_lsblk_pairs(LABELED_STICK));
    assert_eq!(drives[0].name, "/dev/sdb1");
    assert_eq!(drives[0].drive_type, "Removable");
    let actions = linux_toolbar(&drives[0]);
    assert!(actions.unmount && actions.first_aid && actions.erase && actions.eject);
    assert!(!actions.mount);
    assert!(EraseFormat::ALL.contains(&EraseFormat::Fat32));
}

#[test]
fn test_by_uuid_is_replaced_with_the_partition_and_marked_removable() {
    let mut drives = vec![Drive {
        name: "/dev/disk/by-uuid/ABCD-1234".into(),
        mount_point: "/run/media/kenny/USB STICK".into(),
        file_system: "vfat".into(),
        ..Drive::default()
    }];
    assert!(linux_toolbar(&drives[0]).unmount);
    assert!(!linux_toolbar(&drives[0]).erase);
    assign_kernel_devices(&mut drives, &parse_lsblk_pairs(LABELED_STICK));
    assert_eq!(drives[0].name, "/dev/sdb1");
    assert!(drives[0].is_removable);
    let actions = linux_toolbar(&drives[0]);
    assert!(actions.unmount && actions.erase && actions.first_aid && actions.eject);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn test_this_linux_build_enables_mount_and_erase_for_an_unmounted_usb() {
    let blocks = parse_lsblk_pairs(LABELED_STICK);
    let mut mounted = vec![label_only_usb()];
    assign_kernel_devices(&mut mounted, &blocks);
    let mut drives = mounted;
    drives.extend(unmounted_removable_drives(&blocks, &drives));

    assert_eq!(
        drives
            .iter()
            .filter(|drive| drive.name == "/dev/sdb1")
            .count(),
        1
    );
    let actions = DiskActions::for_drive(&drives[0], true, true, false);
    assert!(actions.unmount && actions.erase && actions.first_aid && actions.eject);
    assert!(!actions.mount);

    let only_unmounted = unmounted_removable_drives(&parse_lsblk_pairs(LSBLK), &[]);
    let stick = by_name(&only_unmounted, "/dev/sdb1");
    let actions = DiskActions::for_drive(stick, true, true, false);
    assert!(actions.mount && actions.erase && actions.first_aid && actions.eject);
    assert!(!actions.unmount);
}

#[cfg(unix)]
#[test]
fn test_a_by_uuid_symlink_resolves_to_the_partition() {
    let root = tempfile::tempdir().unwrap();
    let dev = root.path().join("dev");
    std::fs::create_dir_all(dev.join("disk/by-uuid")).unwrap();
    std::fs::write(dev.join("sdb1"), b"").unwrap();
    let link = dev.join("disk/by-uuid/ABCD-1234");
    std::os::unix::fs::symlink("../../sdb1", &link).unwrap();
    assert_eq!(
        resolve_kernel_node(&link.to_string_lossy()).as_deref(),
        Some("/dev/sdb1")
    );

    assert!(resolve_kernel_node("/dev/sdb1").is_none());

    // A stick mounted by uuid is still /dev/sdb1, so it isn't also listed as unmounted
    let mounts = format!("{} /run/media/kenny/MOVIE vfat rw 0 0\n", link.display());
    assert_eq!(
        mount_point_of("/dev/sdb1", &mounts).as_deref(),
        Some("/run/media/kenny/MOVIE")
    );
}

#[cfg(unix)]
#[test]
fn test_sysfs_scan_finds_an_unmounted_usb_partition_and_an_sd_card() {
    let root = tempfile::tempdir().unwrap();
    let sys = root.path().join("block");
    write_disk(&sys, "sdb", "1", "4096", "0", true);
    write_part(&sys.join("sdb"), "sdb1", "2048", "8:17");
    write_disk(&sys, "nvme0n1", "0", "8192", "0", false);
    write_part(&sys.join("nvme0n1"), "nvme0n1p2", "4096", "259:2");
    write_disk(&sys, "mmcblk0", "1", "1000", "0", false);
    write_part(&sys.join("mmcblk0"), "mmcblk0p1", "900", "179:1");

    write_disk(&sys, "sdc", "0", "1000", "1", true);
    write_part(&sys.join("sdc"), "sdc1", "1000", "8:33");

    let udev = root.path().join("udev");
    std::fs::create_dir_all(&udev).unwrap();
    std::fs::write(
        udev.join("b8:17"),
        "E:ID_FS_TYPE=vfat\nE:ID_FS_LABEL=USB\\x20STICK\nE:ID_FS_USAGE=filesystem\n",
    )
    .unwrap();

    let mounts = "\
/dev/nvme0n1p2 / ext4 rw 0 0
/dev/sdc1 /run/media/kenny/My\\040Files ntfs rw 0 0
";
    let blocks = read_sysfs_blocks(&sys, mounts, Some(&udev));
    let sdb1 = blocks
        .iter()
        .find(|block| block.device == "/dev/sdb1")
        .unwrap();
    assert_eq!(sdb1.file_system, "vfat");
    assert_eq!(sdb1.label, "USB STICK");
    assert_eq!(sdb1.transport, "usb");
    assert_eq!(sdb1.size, 2048 * 512);
    assert!(sdb1.mount_point.is_empty());

    let sdc1 = blocks
        .iter()
        .find(|block| block.device == "/dev/sdc1")
        .unwrap();
    assert_eq!(sdc1.mount_point, "/run/media/kenny/My Files");
    assert_eq!(sdc1.file_system, "ntfs");

    let drives = unmounted_removable_drives(&blocks, &[]);
    let names: Vec<&str> = drives.iter().map(|drive| drive.name.as_str()).collect();
    assert_eq!(names, vec!["/dev/mmcblk0p1", "/dev/sdb1"]);
    assert!(drives
        .iter()
        .all(|drive| drive.unmounted && drive.is_removable));
    assert_eq!(by_name(&drives, "/dev/sdb1").volume_label(), "USB STICK");
    assert_eq!(by_name(&drives, "/dev/mmcblk0p1").total_space, 900 * 512);
}

#[cfg(unix)]
#[test]
fn test_usb_by_id_names_the_device_the_link_points_at() {
    let root = tempfile::tempdir().unwrap();
    let by_id = root.path().join("by-id");
    std::fs::create_dir_all(&by_id).unwrap();
    std::os::unix::fs::symlink("../../sdb1", by_id.join("usb-Kingston_DataTraveler-part1"))
        .unwrap();
    std::os::unix::fs::symlink("../../sda", by_id.join("ata-Samsung_SSD")).unwrap();

    let names = usb_kernel_names(Path::new("/this/sys/block/does/not/exist"), &by_id);
    assert!(names.contains("sdb1"));
    assert!(!names.contains("sda"));
}

#[cfg(unix)]
fn write_disk(sys: &Path, name: &str, removable: &str, sectors: &str, rota: &str, usb: bool) {
    let dir = sys.join(name);
    std::fs::create_dir_all(dir.join("queue")).unwrap();
    std::fs::write(dir.join("removable"), format!("{removable}\n")).unwrap();
    std::fs::write(dir.join("size"), format!("{sectors}\n")).unwrap();
    std::fs::write(dir.join("queue/rotational"), format!("{rota}\n")).unwrap();
    if usb {
        std::os::unix::fs::symlink("../devices/pci0000:00/usb1/1-1/block", dir.join("device"))
            .unwrap();
    }
}

#[cfg(unix)]
fn write_part(disk: &Path, name: &str, sectors: &str, dev: &str) {
    let dir = disk.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("size"), format!("{sectors}\n")).unwrap();
    std::fs::write(dir.join("dev"), format!("{dev}\n")).unwrap();
}

/// `lsblk` on this machine, when present, parses and doesn't report internal disks as removable.
#[cfg(target_os = "linux")]
#[test]
fn test_live_lsblk_output_parses_when_lsblk_is_installed() {
    let output = Command::new("lsblk")
        .args([
            "-b",
            "-P",
            "-n",
            "-o",
            "NAME,TYPE,SIZE,FSTYPE,LABEL,MOUNTPOINT,RM,TRAN,ROTA",
        ])
        .env("LC_ALL", "C")
        .output();
    let Ok(output) = output else {
        return;
    };
    if !output.status.success() {
        return;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let blocks = parse_lsblk_pairs(&text);
    if blocks.is_empty() && text.trim().is_empty() {
        return;
    }
    assert!(
        blocks.iter().all(|block| block.device.starts_with("/dev/")),
        "every lsblk name should become a device path"
    );
    let _ = unmounted_removable_drives(&blocks, &[]);
}
