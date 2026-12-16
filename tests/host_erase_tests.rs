use fyndyr::app::message::DiskMessage;
use fyndyr::app::model::Fyndyr;
use fyndyr::hosts::connection::HostConnection;
use fyndyr::hosts::disk_actions::{
    plan_commands_on, reconcile_drive, CommandOutcome, DiskAction, DiskActions, Platform, Tools,
};
use fyndyr::hosts::drive::Drive;
use fyndyr::hosts::erase::{
    can_erase, default_format, describe_erase_failure, erase_command, erase_script,
    formatted_device, mount_point_of, parent_disk, parse_mounts, partition_device, plan_erase_on,
    shell_quote, udisks_mount_point, volume_name, EraseFormat, EraseRequest, EraseScheme,
    EraseStep, EraseTools, Mount, DRIVE_CHANGED_WHILE_WAITING,
};
use fyndyr::hosts::erase_identity::{DiskIdentity, EraseIdentity, VolumeIdentity};

#[cfg(target_os = "linux")]
use fyndyr::hosts::erase_identity::{
    identity_check_script, read_erase_identity, verify_erase_identity, DeviceRoots,
    UNIDENTIFIABLE_DRIVE,
};
use fyndyr::hosts::host::Host;
use fyndyr::message_handlers::disk::{run_erase_request, selected_disk_actions, update_disk};
#[cfg(target_os = "linux")]
use fyndyr::ui::confirm_dialog::state::ConfirmAction;
use fyndyr::ui::confirm_dialog::state::ConfirmDialog;
use fyndyr::ui::host::erase_sheet::EraseSheet;
use fyndyr::ui::sidebar::selection::SidebarSelection;
use fyndyr::ui::toast::state::ToastKind;
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;

fn usb() -> Drive {
    Drive {
        name: "/dev/sdb1".into(),
        mount_point: "/run/media/kenny/USB".into(),
        file_system: "vfat".into(),
        drive_type: "Removable".into(),
        is_removable: true,
        total_space: 64_000_000_000,
        available_space: 20_000_000_000,
        ..Drive::default()
    }
}

fn sd_card() -> Drive {
    Drive {
        name: "/dev/mmcblk0p1".into(),
        mount_point: "/media/kenny/CAMERA".into(),
        file_system: "exfat".into(),
        drive_type: "Removable".into(),
        is_removable: true,
        ..Drive::default()
    }
}

fn root() -> Drive {
    Drive {
        name: "/dev/nvme0n1p2".into(),
        mount_point: "/".into(),
        file_system: "ext4".into(),
        drive_type: "Root".into(),
        ..Drive::default()
    }
}

fn internal() -> Drive {
    Drive {
        name: "/dev/sda1".into(),
        mount_point: "/mnt/data".into(),
        file_system: "ext4".into(),
        drive_type: "Physical".into(),
        ..Drive::default()
    }
}

/// Returns tools with everything installed.
const ALL: EraseTools = EraseTools {
    mkfs_exfat: true,
    mkfs_fat: Some("mkfs.fat"),
    mkfs_ext4: true,
    mkfs_ntfs: true,
    wipefs: true,
    sfdisk: true,
};

const NONE: EraseTools = EraseTools {
    mkfs_exfat: false,
    mkfs_fat: None,
    mkfs_ext4: false,
    mkfs_ntfs: false,
    wipefs: false,
    sfdisk: false,
};

/// Returns /proc/mounts with the system on sda and nvme, and the stick's two partitions mounted.
const MOUNTS: &str = "\
/dev/nvme0n1p2 / ext4 rw,relatime 0 0
/dev/nvme0n1p1 /boot/efi vfat rw 0 0
/dev/sda1 /mnt/data ext4 rw 0 0
/dev/sdb1 /run/media/kenny/USB vfat rw,nosuid,nodev 0 0
/dev/sdb2 /run/media/kenny/My\\040Files exfat rw 0 0
/dev/sdbb1 /run/media/kenny/OTHER vfat rw 0 0
tmpfs /tmp tmpfs rw 0 0
";

fn request(drive: Drive, name: &str, format: EraseFormat, scheme: EraseScheme) -> EraseRequest {
    EraseRequest {
        identity: Box::new(identity_of(&drive)),
        drive,
        name: name.into(),
        format,
        scheme,
    }
}

/// Returns what sysfs would say about the drive's disk and volume.
fn identity_of(drive: &Drive) -> EraseIdentity {
    let Some(disk) = parent_disk(&drive.name) else {
        return EraseIdentity::default();
    };
    let disk = disk.trim_start_matches("/dev/").to_string();
    let volume = drive.name.trim_start_matches("/dev/");
    EraseIdentity {
        volume: (volume != disk).then(|| VolumeIdentity {
            name: volume.into(),
            dev: "8:17".into(),
            size_sectors: "125043376".into(),
        }),
        disk: DiskIdentity {
            name: disk,
            dev: "8:16".into(),
            size_sectors: "125045424".into(),
            removable: "1".into(),
            diskseq: "7".into(),
            serial: "4C530001231115118412".into(),
            wwid: String::new(),
            model: "Cruzer Blade".into(),
        },
    }
}

fn plan(request: &EraseRequest) -> Result<Vec<EraseStep>, String> {
    plan_erase_on(Platform::Linux, request, &ALL, MOUNTS).map(|plan| plan.steps)
}

fn argv(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| part.to_string()).collect()
}

fn unmount(device: &str, mount_point: &str) -> EraseStep {
    EraseStep::Unmount {
        device: device.into(),
        mount_point: mount_point.into(),
    }
}

fn on(platform: Platform, drive: &Drive, listed: bool, local: bool, busy: bool) -> bool {
    DiskActions::for_drive_on(platform, drive, listed, local, busy).erase
}

#[test]
fn test_erase_is_offered_for_a_usb_stick_or_sd_card_on_linux() {
    assert!(on(Platform::Linux, &usb(), true, true, false));
    assert!(on(Platform::Linux, &sd_card(), true, true, false));

    let unmounted = Drive {
        unmounted: true,
        ..usb()
    };
    assert!(on(Platform::Linux, &unmounted, true, true, false));
    let never_mounted = Drive {
        mount_point: String::new(),
        ..usb()
    };
    assert!(on(Platform::Linux, &never_mounted, true, true, false));
}

#[test]
fn test_erase_is_never_offered_for_system_or_internal_volumes() {
    assert!(!on(Platform::Linux, &root(), true, true, false));
    assert!(!on(Platform::Linux, &internal(), true, true, false));
    // Removable, but the system runs from it (a live USB)
    for mount_point in ["/", "/boot", "/home", "/boot/efi"] {
        let live = Drive {
            mount_point: mount_point.into(),
            ..usb()
        };
        assert!(
            !on(Platform::Linux, &live, true, true, false),
            "{mount_point}"
        );
    }
    let home = Drive {
        drive_type: "Home".into(),
        mount_point: String::new(),
        ..usb()
    };
    assert!(!on(Platform::Linux, &home, true, true, false));
}

#[test]
fn test_erase_is_off_remotely_busy_unlisted_or_on_a_mac() {
    assert!(!on(Platform::Linux, &usb(), true, false, false));
    assert!(!on(Platform::Linux, &usb(), true, true, true));
    assert!(!on(Platform::Linux, &usb(), false, true, false));
    assert!(!on(Platform::MacOs, &usb(), true, true, false));
    let mac_usb = Drive {
        name: "USB".into(),
        mount_point: "/Volumes/USB".into(),
        ..usb()
    };
    assert!(!on(Platform::MacOs, &mac_usb, true, true, false));
}

#[test]
fn test_erase_needs_a_device_on_a_disk_it_understands() {
    for name in [
        "USB Stick",
        "/dev/mapper/luks-1234",
        "/dev/dm-0",
        "/dev/md0",
        "/dev/sr0",
    ] {
        let drive = Drive {
            name: name.into(),
            ..usb()
        };
        assert!(!can_erase(Platform::Linux, &drive), "{name}");
    }
}

#[test]
fn test_the_sheet_lists_every_common_format() {
    let common = vec![
        EraseFormat::ExFat,
        EraseFormat::Fat32,
        EraseFormat::Ext4,
        EraseFormat::Ntfs,
    ];
    assert_eq!(ALL.formats(), common);
    assert_eq!(
        NONE.formats(),
        common,
        "list them even when mkfs is missing"
    );
}

#[test]
fn test_available_formats_follow_the_installed_mkfs_programs() {
    assert_eq!(
        ALL.available_formats(),
        vec![
            EraseFormat::ExFat,
            EraseFormat::Fat32,
            EraseFormat::Ext4,
            EraseFormat::Ntfs
        ]
    );
    assert!(NONE.available_formats().is_empty());
    let dosfstools_only = EraseTools {
        mkfs_fat: Some("mkfs.vfat"),
        ..NONE
    };
    assert_eq!(
        dosfstools_only.available_formats(),
        vec![EraseFormat::Fat32]
    );
    let no_exfat = EraseTools {
        mkfs_exfat: false,
        ..ALL
    };
    assert_eq!(no_exfat.available_formats()[0], EraseFormat::Fat32);
    let linux_only = EraseTools {
        mkfs_ext4: true,
        ..NONE
    };
    assert_eq!(linux_only.available_formats(), vec![EraseFormat::Ext4]);
}

#[test]
fn test_exfat_then_fat32_is_the_default() {
    assert_eq!(default_format(&ALL), Some(EraseFormat::ExFat));
    let no_exfat = EraseTools {
        mkfs_exfat: false,
        ..ALL
    };
    assert_eq!(default_format(&no_exfat), Some(EraseFormat::Fat32));
    assert_eq!(default_format(&NONE), None);
}

#[test]
fn test_a_new_partition_map_needs_wipefs_and_sfdisk() {
    assert_eq!(
        ALL.schemes(),
        vec![EraseScheme::LeaveAsIs, EraseScheme::Mbr, EraseScheme::Gpt]
    );
    let no_sfdisk = EraseTools {
        sfdisk: false,
        ..ALL
    };
    assert_eq!(no_sfdisk.schemes(), vec![EraseScheme::LeaveAsIs]);
}

#[test]
fn test_the_sheet_starts_with_the_name_exfat_and_leave_as_is() {
    let sheet = EraseSheet::new(usb(), &ALL);
    assert_eq!(sheet.name, "USB");
    assert_eq!(sheet.format, EraseFormat::ExFat);
    assert_eq!(sheet.scheme, EraseScheme::LeaveAsIs);
    assert_eq!(EraseSheet::new(usb(), &NONE).format, EraseFormat::ExFat);
}

#[test]
fn test_names_are_kept_as_each_format_allows() {
    assert_eq!(volume_name("My Stick", EraseFormat::Fat32), "MY STICK");
    assert_eq!(
        volume_name("photos.2024/*", EraseFormat::Fat32),
        "PHOTOS2024"
    );
    assert_eq!(
        volume_name("A very long stick name", EraseFormat::Fat32),
        "A VERY LONG"
    );
    // ü isn't allowed in a FAT name; then it's cut to 11
    assert_eq!(
        volume_name("Fotos für Oma", EraseFormat::Fat32),
        "FOTOS FR OM"
    );
    assert_eq!(
        volume_name("A very long stick name", EraseFormat::ExFat),
        "A very long sti"
    );
    assert_eq!(
        volume_name("Fotos für Oma", EraseFormat::ExFat),
        "Fotos für Oma"
    );
    assert_eq!(volume_name("a:b?c", EraseFormat::ExFat), "abc");
    assert_eq!(volume_name("ééééééééé", EraseFormat::Ext4), "éééééééé");
    assert_eq!(volume_name(&"x".repeat(40), EraseFormat::Ntfs).len(), 32);
    assert_eq!(volume_name("  ", EraseFormat::ExFat), "Untitled");
    assert_eq!(volume_name("???", EraseFormat::Fat32), "UNTITLED");
}

#[test]
fn test_the_disk_a_partition_is_on() {
    for (device, disk) in [
        ("/dev/sdb1", "/dev/sdb"),
        ("/dev/sdb", "/dev/sdb"),
        ("/dev/sdaa12", "/dev/sdaa"),
        ("/dev/vdb3", "/dev/vdb"),
        ("/dev/xvda1", "/dev/xvda"),
        ("/dev/nvme0n1p1", "/dev/nvme0n1"),
        ("/dev/nvme10n2p15", "/dev/nvme10n2"),
        ("/dev/nvme0n1", "/dev/nvme0n1"),
        ("/dev/mmcblk0p2", "/dev/mmcblk0"),
        ("/dev/mmcblk0", "/dev/mmcblk0"),
        ("/dev/loop0p1", "/dev/loop0"),
    ] {
        assert_eq!(parent_disk(device).as_deref(), Some(disk), "{device}");
    }
    for device in [
        "sdb1",
        "/dev/",
        "/dev/sd1",
        "/dev/sdB1",
        "/dev/nvme0",
        "/dev/nvme0n1p",
        "/dev/nvmexn1p1",
        "/dev/mmcblk0px",
        "/dev/mapper/luks",
        "/dev/dm-0",
        "/dev/md127",
        "/dev/sr0",
        "/dev/disk/by-id/usb-1",
    ] {
        assert_eq!(parent_disk(device), None, "{device}");
    }
}

#[test]
fn test_the_first_partition_of_a_disk() {
    assert_eq!(partition_device("/dev/sdb", 1), "/dev/sdb1");
    assert_eq!(partition_device("/dev/nvme0n1", 1), "/dev/nvme0n1p1");
    assert_eq!(partition_device("/dev/mmcblk0", 1), "/dev/mmcblk0p1");
}

#[test]
fn test_mounts_are_read_with_their_spaces() {
    let mounts = parse_mounts(MOUNTS);
    assert!(mounts.contains(&Mount {
        source: "/dev/sdb2".into(),
        mount_point: "/run/media/kenny/My Files".into(),
    }));
    assert_eq!(mounts.len(), 7);
}

#[test]
fn test_leave_as_is_reformats_only_the_volume() {
    let steps = plan(&request(
        usb(),
        "Stick",
        EraseFormat::ExFat,
        EraseScheme::LeaveAsIs,
    ))
    .unwrap();
    assert_eq!(
        steps,
        vec![
            unmount("/dev/sdb1", "/run/media/kenny/USB"),
            EraseStep::Wipe("/dev/sdb1".into()),
            EraseStep::Format(argv(&["mkfs.exfat", "-L", "Stick", "/dev/sdb1"])),
            EraseStep::Sync,
        ]
    );
}

#[test]
fn test_master_boot_record_starts_the_whole_stick_over() {
    let steps = plan(&request(
        usb(),
        "old car",
        EraseFormat::Fat32,
        EraseScheme::Mbr,
    ))
    .unwrap();
    assert_eq!(
        steps,
        vec![
            // Every partition of sdb, never sdbb or sda
            unmount("/dev/sdb2", "/run/media/kenny/My Files"),
            unmount("/dev/sdb1", "/run/media/kenny/USB"),
            EraseStep::Wipe("/dev/sdb".into()),
            EraseStep::Partition {
                disk: "/dev/sdb".into(),
                table: "dos",
                partition_type: "c",
            },
            EraseStep::WaitForDevice("/dev/sdb1".into()),
            EraseStep::Wipe("/dev/sdb1".into()),
            EraseStep::Format(argv(&[
                "mkfs.fat",
                "-F",
                "32",
                "-n",
                "OLD CAR",
                "/dev/sdb1"
            ])),
            EraseStep::Sync,
        ]
    );
}

#[test]
fn test_guid_partition_map_on_an_sd_card() {
    let steps = plan(&request(
        sd_card(),
        "Camera",
        EraseFormat::ExFat,
        EraseScheme::Gpt,
    ))
    .unwrap();
    assert!(steps.contains(&EraseStep::Partition {
        disk: "/dev/mmcblk0".into(),
        table: "gpt",
        partition_type: "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7",
    }));
    assert!(steps.contains(&EraseStep::Format(argv(&[
        "mkfs.exfat",
        "-L",
        "Camera",
        "/dev/mmcblk0p1"
    ]))));
}

#[test]
fn test_partition_types_match_the_format() {
    let types = |scheme| {
        EraseFormat::ALL.map(|format| {
            plan(&request(usb(), "X", format, scheme))
                .unwrap()
                .into_iter()
                .find_map(|step| match step {
                    EraseStep::Partition { partition_type, .. } => Some(partition_type),
                    _ => None,
                })
                .unwrap()
        })
    };
    assert_eq!(types(EraseScheme::Mbr), ["7", "c", "83", "7"]);
    let basic = "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7";
    let linux = "0FC63DAF-8483-4772-8E79-3D69D8477DE4";
    assert_eq!(types(EraseScheme::Gpt), [basic, basic, linux, basic]);
}

/// Checks every step stays on the selected stick and no mkfs is forced on a partition
/// (only a partition-less "superfloppy" needs -I / -F).
#[test]
fn test_no_step_touches_another_disk_and_nothing_is_forced() {
    for scheme in EraseScheme::ALL {
        for format in EraseFormat::ALL {
            let steps = plan(&request(usb(), "X", format, scheme)).unwrap();
            for step in &steps {
                let device = match step {
                    EraseStep::Wipe(device) | EraseStep::WaitForDevice(device) => device.clone(),
                    EraseStep::Partition { disk, .. } => disk.clone(),
                    EraseStep::Format(command) => {
                        for flag in ["-I", "--force"] {
                            assert!(!command.iter().any(|arg| arg == flag), "{command:?}");
                        }
                        if format == EraseFormat::Ext4 {
                            assert!(!command.iter().any(|arg| arg == "-F"), "{command:?}");
                        }
                        command.last().unwrap().clone()
                    }
                    EraseStep::Unmount {
                        device,
                        mount_point,
                    } => {
                        assert!(
                            mount_point.starts_with("/run/media/kenny/"),
                            "{mount_point}"
                        );
                        assert_eq!(parent_disk(device).as_deref(), Some("/dev/sdb"), "{device}");
                        if !scheme.whole_disk() {
                            assert_eq!(device, "/dev/sdb1", "{device}");
                        }
                        continue;
                    }
                    EraseStep::Sync => continue,
                };
                assert!(device == "/dev/sdb" || device == "/dev/sdb1", "{step:?}");
                if !scheme.whole_disk() {
                    assert_eq!(device, "/dev/sdb1", "{step:?}");
                }
            }
        }
    }
}

#[test]
fn test_a_partitionless_stick_is_formatted_whole() {
    let superfloppy = Drive {
        name: "/dev/sdc".into(),
        mount_point: "/run/media/kenny/OLD".into(),
        ..usb()
    };
    let steps = plan(&request(
        superfloppy,
        "old",
        EraseFormat::Fat32,
        EraseScheme::LeaveAsIs,
    ))
    .unwrap();
    assert!(steps.contains(&EraseStep::Format(argv(&[
        "mkfs.fat", "-F", "32", "-n", "OLD", "-I", "/dev/sdc"
    ]))));
}

#[test]
fn test_erase_refuses_system_and_internal_volumes() {
    for drive in [root(), internal()] {
        let request = request(drive, "X", EraseFormat::ExFat, EraseScheme::LeaveAsIs);
        assert!(plan(&request).is_err());
    }
    let no_device = Drive {
        name: "USB".into(),
        ..usb()
    };
    assert!(plan(&request(
        no_device,
        "X",
        EraseFormat::ExFat,
        EraseScheme::LeaveAsIs
    ))
    .unwrap_err()
    .contains("device"));
}

#[test]
fn test_a_whole_disk_holding_the_system_is_never_wiped() {
    // A live USB: sdb1 is /, the selected volume is its data partition
    let mounts = "/dev/sdb1 / ext4 rw 0 0\n/dev/sdb2 /run/media/kenny/DATA exfat rw 0 0\n";
    let data = Drive {
        name: "/dev/sdb2".into(),
        mount_point: "/run/media/kenny/DATA".into(),
        ..usb()
    };
    for scheme in [EraseScheme::Mbr, EraseScheme::Gpt] {
        let error = plan_erase_on(
            Platform::Linux,
            &request(data.clone(), "X", EraseFormat::ExFat, scheme),
            &ALL,
            mounts,
        )
        .unwrap_err();
        assert!(error.contains("/dev/sdb"), "{error}");
    }

    assert!(plan_erase_on(
        Platform::Linux,
        &request(data, "X", EraseFormat::ExFat, EraseScheme::LeaveAsIs),
        &ALL,
        mounts
    )
    .is_ok());
}

#[test]
fn test_erase_refuses_what_cant_be_made_here() {
    let error = plan_erase_on(
        Platform::Linux,
        &request(usb(), "X", EraseFormat::ExFat, EraseScheme::LeaveAsIs),
        &NONE,
        MOUNTS,
    )
    .unwrap_err();
    assert!(error.contains("exfatprogs"), "{error}");
    let fat_only = EraseTools {
        mkfs_fat: Some("mkfs.fat"),
        ..NONE
    };
    assert!(plan_erase_on(
        Platform::Linux,
        &request(usb(), "X", EraseFormat::Fat32, EraseScheme::Mbr),
        &fat_only,
        MOUNTS
    )
    .unwrap_err()
    .contains("sfdisk"));
}

#[test]
fn test_a_mac_never_erases() {
    let error = plan_erase_on(
        Platform::MacOs,
        &request(usb(), "X", EraseFormat::ExFat, EraseScheme::LeaveAsIs),
        &ALL,
        MOUNTS,
    )
    .unwrap_err();
    assert!(error.contains("Linux"), "{error}");

    assert!(
        plan_commands_on(Platform::Linux, DiskAction::Erase, &usb(), Tools::default()).is_err()
    );
}

#[test]
fn test_names_reach_the_shell_quoted() {
    for text in [
        "plain",
        "Kenny's USB",
        "a'b\"c$(rm -rf /)`x`;|&",
        "' ; reboot #",
        "",
    ] {
        let output = Command::new("/bin/sh")
            .args(["-c", &format!("printf %s {}", shell_quote(text))])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout), text);
    }
}

#[test]
fn test_one_script_runs_as_root_with_one_password() {
    let plan = plan_erase_on(
        Platform::Linux,
        &request(usb(), "it's", EraseFormat::ExFat, EraseScheme::Mbr),
        &ALL,
        MOUNTS,
    )
    .unwrap();
    let script = erase_script(&plan);
    assert!(script.starts_with("set -e\n"));
    assert!(
        script.contains("udisksctl unmount -b '/dev/sdb2' || umount '/run/media/kenny/My Files'")
    );
    assert!(script.contains("udevadm trigger --settle -c change -s block '/dev/sdb1'"));
    assert!(script.contains("| sfdisk --wipe always --wipe-partitions always '/dev/sdb'"));
    assert!(script.contains("'mkfs.exfat' '-L' 'it'\\''s' '/dev/sdb1'"));
    assert!(!script.contains("umount -f") && !script.contains("umount -l"));

    let pkexec = Tools {
        pkexec: true,
        sudo: true,
        ..Tools::default()
    };
    let command = erase_command(&plan, pkexec).unwrap();
    assert_eq!(&command[..3], &argv(&["pkexec", "/bin/sh", "-c"])[..]);
    assert_eq!(command[3], script);
    let desktop = Tools {
        graphical: true,
        ..pkexec
    };
    let gui = erase_command(&plan, desktop).unwrap();
    assert_eq!(
        &gui[..4],
        &argv(&["pkexec", "--disable-internal-agent", "/bin/sh", "-c"])[..]
    );
    assert_eq!(gui[4], script);
    let sudo = Tools {
        sudo: true,
        ..Tools::default()
    };
    assert_eq!(
        &erase_command(&plan, sudo).unwrap()[..2],
        &argv(&["sudo", "-n"])[..]
    );
    let root = Tools {
        root: true,
        pkexec: true,
        ..Tools::default()
    };
    assert_eq!(erase_command(&plan, root).unwrap()[0], "/bin/sh");
    assert!(erase_command(&plan, Tools::default()).is_err());
}

#[test]
fn test_erase_failures_read_plainly() {
    let outcome = |code, output: &str| CommandOutcome {
        code,
        output: output.into(),
    };
    assert!(describe_erase_failure("USB", &outcome(None, "")).contains("in time"));
    assert!(describe_erase_failure(
        "USB",
        &outcome(
            Some(127),
            "Error executing command as another user: No authentication agent found.",
        )
    )
    .contains("polkit"));
    assert!(describe_erase_failure("USB", &outcome(Some(126), "")).contains("cancelled"));
    assert!(describe_erase_failure(
        "USB",
        &outcome(Some(32), "umount: /run/media/kenny/USB: target is busy.")
    )
    .contains("in use"));
    assert!(
        describe_erase_failure("USB", &outcome(Some(1), "sudo: a password is required"))
            .contains("administrator")
    );
    assert_eq!(
        describe_erase_failure("USB", &outcome(Some(1), "mkfs.fat 4.2\nToo few clusters\n")),
        "Too few clusters"
    );
}

fn model_with(host: Host) -> Fyndyr {
    static DATA_HOME: Once = Once::new();
    DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
    let mut model = Fyndyr {
        host_ip: host.ip.clone(),
        selected_sidebar: SidebarSelection::Host,
        ..Default::default()
    };
    model
        .host_connections
        .insert(host.ip.clone(), HostConnection::Disconnected { host });
    model
}

fn local_with(active: Drive) -> Host {
    Host {
        name: "studio".into(),
        ip: "127.0.0.1".into(),
        active_drive: active,
        drives: vec![root(), internal(), usb()],
        ..Default::default()
    }
}

#[test]
fn test_the_toolbar_offers_erase_for_the_selected_stick_only() {
    let erase = |drive| selected_disk_actions(&model_with(local_with(drive))).erase;
    assert_eq!(erase(usb()), cfg!(not(target_os = "macos")));
    assert!(!erase(root()));
    assert!(!erase(internal()));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn test_erase_opens_the_sheet_or_says_what_to_install() {
    let mut model = model_with(local_with(usb()));
    let _ = update_disk(DiskMessage::Erase { drive: usb() }, &mut model);

    match &model.erase_sheet {
        Some(sheet) => assert_eq!(sheet.drive, usb()),
        None => assert!(model.toasts.items()[0].body.contains("exfatprogs")),
    }
    assert!(model.confirm_dialog.is_none());
    assert_eq!(model.disk_action, None);
}

#[test]
fn test_erase_ignores_unsafe_targets() {
    for (drive, host_ip) in [
        (root(), "127.0.0.1"),
        (internal(), "127.0.0.1"),
        (usb(), "10.0.0.5"),
    ] {
        let mut host = local_with(drive.clone());
        host.ip = host_ip.into();
        let mut model = model_with(host);
        let _ = update_disk(
            DiskMessage::Erase {
                drive: drive.clone(),
            },
            &mut model,
        );
        assert!(model.erase_sheet.is_none());
        // A stale or forged question runs nothing
        let _ = run_erase_request(
            request(drive.clone(), "X", EraseFormat::ExFat, EraseScheme::Mbr),
            &mut model,
        );
        let _ = update_disk(
            DiskMessage::Run {
                action: DiskAction::Erase,
                drive,
            },
            &mut model,
        );
        assert_eq!(model.disk_action, None);
        assert!(model.toasts.items().is_empty());
        assert!(model.confirm_dialog.is_none());
    }
}

#[test]
fn test_erase_never_runs_without_its_sheet_and_question() {
    let mut model = model_with(local_with(usb()));
    let _ = update_disk(
        DiskMessage::Run {
            action: DiskAction::Erase,
            drive: usb(),
        },
        &mut model,
    );
    assert_eq!(model.disk_action, None);
    assert!(model.confirm_dialog.is_none());
}

#[cfg(not(target_os = "macos"))]
#[test]
fn test_the_sheet_asks_once_more_before_erasing() {
    let fake = fake_sys("sheet", "sdb");
    let mut model = model_with(local_with(usb()));
    model.device_roots = fake.roots.clone();
    model.erase_sheet = Some(EraseSheet::new(usb(), &ALL));
    let _ = update_disk(DiskMessage::EraseName("Old Car".into()), &mut model);
    let _ = update_disk(DiskMessage::EraseFormat(EraseFormat::Fat32), &mut model);
    let _ = update_disk(DiskMessage::EraseScheme(EraseScheme::Mbr), &mut model);
    let sheet = model.erase_sheet.as_ref().unwrap();
    assert_eq!(sheet.volume_name(), "OLD CAR");

    let _ = update_disk(DiskMessage::EraseSubmit, &mut model);
    assert!(model.erase_sheet.is_none());
    let dialog = model.confirm_dialog.as_ref().unwrap();
    assert!(dialog.destructive);
    assert_eq!(dialog.confirm_label, "Erase");
    assert_eq!(dialog.title, "Erase \u{201c}USB\u{201d}?");
    assert!(dialog.message.contains("permanently deleted"));
    match &dialog.action {
        ConfirmAction::Erase(request) => {
            assert_eq!(request.format, EraseFormat::Fat32);
            assert_eq!(request.scheme, EraseScheme::Mbr);

            assert_eq!(*request.identity, fake.identity("sdb"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(model.disk_action, None);
}

#[test]
fn test_the_sheet_lists_formats_it_cannot_make_yet_and_cancels() {
    let mut model = model_with(local_with(usb()));
    let fat_only = EraseTools {
        mkfs_fat: Some("mkfs.fat"),
        ..NONE
    };
    model.erase_sheet = Some(EraseSheet::new(usb(), &fat_only));
    assert_eq!(
        model.erase_sheet.as_ref().unwrap().format,
        EraseFormat::Fat32
    );
    let _ = update_disk(DiskMessage::EraseFormat(EraseFormat::Ntfs), &mut model);
    let sheet = model.erase_sheet.as_ref().unwrap();
    assert_eq!(sheet.format, EraseFormat::Ntfs);
    assert!(
        !sheet.can_make_format(),
        "NTFS stays listed; Erase needs ntfs-3g"
    );
    let _ = update_disk(DiskMessage::EraseScheme(EraseScheme::Gpt), &mut model);
    // fat_only has no wipefs/sfdisk, so GPT isn't offered
    assert_eq!(
        model.erase_sheet.as_ref().unwrap().scheme,
        EraseScheme::LeaveAsIs
    );
    let _ = update_disk(DiskMessage::EraseCancel, &mut model);
    assert!(model.erase_sheet.is_none());
    assert!(model.confirm_dialog.is_none());
}

#[test]
fn test_the_question_says_what_will_be_lost() {
    let volume = ConfirmDialog::erase(request(
        usb(),
        "x",
        EraseFormat::ExFat,
        EraseScheme::LeaveAsIs,
    ));
    assert!(volume
        .message
        .starts_with("All data on this volume will be permanently deleted."));
    let disk = ConfirmDialog::erase(request(usb(), "x", EraseFormat::ExFat, EraseScheme::Gpt));
    assert!(disk.message.contains("other volumes"), "{}", disk.message);
}

#[test]
fn test_a_finished_erase_reports_and_frees_the_toolbar() {
    let mut model = model_with(local_with(usb()));
    model.disk_action = Some(DiskAction::Erase);
    let _ = update_disk(
        DiskMessage::EraseFinished {
            request: request(usb(), "Stick", EraseFormat::ExFat, EraseScheme::LeaveAsIs),
            notice: 0,
            result: Ok(CommandOutcome {
                code: Some(0),
                output: String::new(),
            }),
        },
        &mut model,
    );
    assert_eq!(model.disk_action, None);
    let toast = model.toasts.items().last().unwrap();
    assert_eq!(toast.kind, ToastKind::Info);
    assert!(
        toast.body.contains("\u{201c}Stick\u{201d}"),
        "{}",
        toast.body
    );
    // The selected volume is the one just created, not the pre-format folder
    let selected = model.active_host().unwrap().active_drive.clone();
    assert_eq!(selected.name, "/dev/sdb1");
    assert_eq!(selected.label, "Stick");
    assert_eq!(selected.file_system, "exfat");
    assert_eq!(
        model
            .active_host()
            .unwrap()
            .drives
            .iter()
            .filter(|drive| drive.name == "/dev/sdb1")
            .count(),
        1
    );

    model.disk_action = Some(DiskAction::Erase);
    let _ = update_disk(
        DiskMessage::EraseFinished {
            request: request(usb(), "Stick", EraseFormat::ExFat, EraseScheme::LeaveAsIs),
            notice: 0,
            result: Ok(CommandOutcome {
                code: Some(32),
                output: "umount: /run/media/kenny/USB: target is busy.".into(),
            }),
        },
        &mut model,
    );
    assert_eq!(model.disk_action, None);
    let toast = model.toasts.items().last().unwrap();
    assert_eq!(toast.kind, ToastKind::Error);
    assert!(toast.body.contains("in use"), "{}", toast.body);
}

#[test]
fn test_udisks_names_the_folder_it_mounted() {
    assert_eq!(
        udisks_mount_point("Mounted /dev/sda1 at /run/media/kenny/MOVIE.").as_deref(),
        Some("/run/media/kenny/MOVIE")
    );
    let already =
        "Error mounting /dev/sda1: GDBus.Error:org.freedesktop.UDisks2.Error.AlreadyMounted: \
         Device /dev/sda1 is already mounted at `/run/media/kenny/MOVIE'.";
    assert_eq!(
        udisks_mount_point(already).as_deref(),
        Some("/run/media/kenny/MOVIE")
    );
    assert_eq!(
        udisks_mount_point("already mounted at `/run/media/kenny/My Files'.").as_deref(),
        Some("/run/media/kenny/My Files")
    );
    assert_eq!(udisks_mount_point("mkfs.exfat: at cluster 3"), None);
}

#[test]
fn test_a_reported_folder_that_is_not_mounted_is_not_where_files_go() {
    let mut model = model_with(local_with(usb()));
    let _ = update_disk(
        DiskMessage::EraseFinished {
            request: request(usb(), "MOVIE", EraseFormat::ExFat, EraseScheme::LeaveAsIs),
            notice: 0,
            result: Ok(CommandOutcome {
                code: Some(0),
                output: "Mounted at /run/media/kenny/MOVIE\n".into(),
            }),
        },
        &mut model,
    );
    let selected = model.active_host().unwrap().active_drive.clone();
    assert_eq!(selected.label, "MOVIE");
    assert_eq!(selected.file_system, "exfat");
    // Off Linux, proc_mounts() is empty; only a real mount table can show it isn't mounted
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    if !mounts.is_empty() && !mounts.contains(" /run/media/kenny/MOVIE ") {
        assert!(
            selected.unmounted,
            "Host must not open a folder udisks only remembers"
        );
        assert!(selected.mount_point.is_empty(), "{}", selected.mount_point);
    }
    if mounts.is_empty() {
        assert_eq!(selected.mount_point, "/run/media/kenny/MOVIE");
        assert!(!selected.unmounted);
    }
}

#[test]
fn test_the_formatted_device_is_the_partition_that_gets_the_files() {
    assert_eq!(
        formatted_device(&usb(), EraseScheme::LeaveAsIs).as_deref(),
        Some("/dev/sdb1")
    );
    assert_eq!(
        formatted_device(&usb(), EraseScheme::Gpt).as_deref(),
        Some("/dev/sdb1")
    );
    assert_eq!(
        formatted_device(&sd_card(), EraseScheme::Mbr).as_deref(),
        Some("/dev/mmcblk0p1")
    );
}

#[test]
fn test_a_stale_mount_flag_follows_the_mount_table() {
    let mounted = "/dev/sdb1 /run/media/kenny/MOVIE vfat rw 0 0\n";
    let mut hidden = usb();
    hidden.unmounted = true;
    hidden.mount_point.clear();
    let live = reconcile_drive(&hidden, mounted);
    assert!(!live.unmounted);
    assert_eq!(live.mount_point, "/run/media/kenny/MOVIE");

    let elsewhere = "/dev/nvme0n1p2 / ext4 rw 0 0\n";
    let stale = reconcile_drive(&usb(), elsewhere);
    assert!(stale.unmounted);
    assert!(stale.mount_point.is_empty());
    assert_eq!(stale.label, "USB");

    assert_eq!(
        mount_point_of(
            "/dev/sdb1",
            "/dev/sdb1 /run/media/kenny/MOVIE vfat rw 0 0\n"
        )
        .as_deref(),
        Some("/run/media/kenny/MOVIE")
    );
}

// A stick swapped during the password prompt must never be erased

/// A fake sysfs and /dev with one USB stick: `disk` and its partition 1, with serial and model.
/// The nodes link to /dev/null (1:3) and /dev/zero (1:5), so `stat` sees real device numbers.
#[cfg(target_os = "linux")]
struct FakeSys {
    roots: DeviceRoots,
    sys: PathBuf,
    disk_dir: PathBuf,
    usb_dir: PathBuf,
}

#[cfg(target_os = "linux")]
const SERIAL: &str = "4C530001231115118412";
#[cfg(target_os = "linux")]
const SCSI: &str = "devices/pci0000:00/0000:00:14.0/usb2/2-1/2-1:1.0/host6/target6:0:0/6:0:0:0";

#[cfg(target_os = "linux")]
fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
}

#[cfg(target_os = "linux")]
fn fake_sys(tag: &str, disk: &str) -> FakeSys {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("erase-identity")
        .join(tag);
    let _ = std::fs::remove_dir_all(&base);
    let sys = base.join("sys");
    let dev = base.join("dev");
    let udev = base.join("udev");
    std::fs::create_dir_all(&udev).unwrap();
    let hub = sys.join("devices/pci0000:00/0000:00:14.0/usb2");
    let usb_dir = hub.join("2-1");
    let scsi = sys.join(SCSI);
    let disk_dir = scsi.join("block").join(disk);
    let part = disk_dir.join(format!("{disk}1"));
    std::fs::create_dir_all(&part).unwrap();
    std::fs::create_dir_all(sys.join("class/block")).unwrap();
    std::fs::create_dir_all(&dev).unwrap();
    // The root hub's "serial" (its PCI address) is never used
    write(&hub.join("idVendor"), "1d6b\n");
    write(&hub.join("serial"), "0000:00:14.0\n");
    write(&usb_dir.join("idVendor"), "0781\n");
    write(&usb_dir.join("serial"), &format!("{SERIAL}\n"));
    write(&scsi.join("model"), "Cruzer Blade    \n");
    write(&disk_dir.join("dev"), "1:3\n");
    write(&disk_dir.join("size"), "60063744\n");
    write(&disk_dir.join("removable"), "1\n");
    write(&disk_dir.join("diskseq"), "42\n");
    std::os::unix::fs::symlink("../../../6:0:0:0", disk_dir.join("device")).unwrap();
    write(&part.join("dev"), "1:5\n");
    write(&part.join("size"), "60061696\n");
    std::os::unix::fs::symlink(
        format!("../../{SCSI}/block/{disk}"),
        sys.join("class/block").join(disk),
    )
    .unwrap();
    std::os::unix::fs::symlink("/dev/null", dev.join(disk)).unwrap();
    std::os::unix::fs::symlink("/dev/zero", dev.join(format!("{disk}1"))).unwrap();
    FakeSys {
        roots: DeviceRoots { sys, dev, udev },
        disk_dir,
        usb_dir,
        sys: base.join("sys"),
    }
}

#[cfg(target_os = "linux")]
impl FakeSys {
    /// Returns the identity the fake stick should read as.
    fn identity(&self, disk: &str) -> EraseIdentity {
        EraseIdentity {
            disk: DiskIdentity {
                name: disk.into(),
                dev: "1:3".into(),
                size_sectors: "60063744".into(),
                removable: "1".into(),
                diskseq: "42".into(),
                serial: SERIAL.into(),
                wwid: String::new(),
                model: "Cruzer Blade".into(),
            },
            volume: Some(VolumeIdentity {
                name: format!("{disk}1"),
                dev: "1:5".into(),
                size_sectors: "60061696".into(),
            }),
        }
    }
}

/// Runs the script's drive check (and `then`) under /bin/sh, bash and dash when installed; returns each exit code and stderr.
#[cfg(target_os = "linux")]
fn run_check(identity: &EraseIdentity, roots: &DeviceRoots, then: &str) -> Vec<(i32, String)> {
    let script = format!("set -e\n{}{then}", identity_check_script(identity, roots));
    let mut shells = vec!["/bin/sh".to_string()];
    for shell in ["/bin/bash", "/usr/bin/bash", "/bin/dash", "/usr/bin/dash"] {
        let name = Path::new(shell).file_name().unwrap();
        if Path::new(shell).exists()
            && !shells
                .iter()
                .any(|known| Path::new(known).file_name() == Some(name))
        {
            shells.push(shell.to_string());
        }
    }
    shells
        .iter()
        .map(|shell| {
            let output = Command::new(shell).args(["-c", &script]).output().unwrap();
            (
                output.status.code().unwrap_or(-1),
                String::from_utf8_lossy(&output.stderr).into_owned(),
            )
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn assert_check_passes(identity: &EraseIdentity, roots: &DeviceRoots) {
    for (code, stderr) in run_check(identity, roots, "") {
        assert_eq!(code, 0, "{stderr}");
    }
    verify_erase_identity(identity, roots).unwrap();
}

/// Checks both checks refuse, the script with exit 3 and the marker naming `what`.
#[cfg(target_os = "linux")]
fn assert_check_refuses(identity: &EraseIdentity, roots: &DeviceRoots, what: &str) {
    for (code, stderr) in run_check(identity, roots, "echo SHOULD-NOT-RUN >&2\n") {
        assert_eq!(code, 3, "{what}: {stderr}");
        assert!(
            stderr.contains("fyndyr: the drive changed") && stderr.contains(what),
            "{what}: {stderr}"
        );
        assert!(!stderr.contains("SHOULD-NOT-RUN"), "{stderr}");
    }
    assert!(verify_erase_identity(identity, roots).is_err(), "{what}");
}

#[cfg(target_os = "linux")]
#[test]
fn test_the_drive_is_identified_from_sysfs() {
    let fake = fake_sys("read", "sdz");
    let identity = read_erase_identity(&fake.roots, "/dev/sdz1").unwrap();
    assert_eq!(identity, fake.identity("sdz"));
    assert_eq!(identity.disk.size_bytes(), 60063744 * 512);

    let whole = read_erase_identity(&fake.roots, "/dev/sdz").unwrap();
    assert_eq!(whole.disk, identity.disk);
    assert_eq!(whole.volume, None);

    assert!(read_erase_identity(&fake.roots, "/dev/sdy1").is_err());
    assert!(read_erase_identity(&fake.roots, "/dev/sdz2").is_err());
    assert!(read_erase_identity(&fake.roots, "/dev/mapper/luks").is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn test_a_stick_without_a_serial_number_never_takes_the_hubs() {
    let fake = fake_sys("no-serial", "sdz");
    std::fs::remove_file(fake.usb_dir.join("serial")).unwrap();
    let identity = read_erase_identity(&fake.roots, "/dev/sdz1").unwrap();
    assert_eq!(identity.disk.serial, "");

    assert_check_passes(&identity, &fake.roots);

    write(&fake.disk_dir.join("device/wwid"), "naa.5000c500a1b2c3d4\n");
    let identity = read_erase_identity(&fake.roots, "/dev/sdz1").unwrap();
    assert_eq!(identity.disk.wwid, "naa.5000c500a1b2c3d4");
    assert_check_passes(&identity, &fake.roots);
}

#[cfg(target_os = "linux")]
#[test]
fn test_a_drive_with_nothing_unique_is_never_identified() {
    // Without a serial, WWN or disk sequence number, a swap in the same slot couldn't be noticed
    let fake = fake_sys("anonymous", "sdz");
    std::fs::remove_file(fake.usb_dir.join("serial")).unwrap();
    std::fs::remove_file(fake.disk_dir.join("diskseq")).unwrap();
    for device in ["/dev/sdz1", "/dev/sdz"] {
        assert_eq!(
            read_erase_identity(&fake.roots, device),
            Err(UNIDENTIFIABLE_DRIVE.to_string())
        );
    }

    write(&fake.disk_dir.join("device/wwid"), "naa.5000c500a1b2c3d4\n");
    assert!(read_erase_identity(&fake.roots, "/dev/sdz1").is_ok());
    std::fs::remove_file(fake.disk_dir.join("device/wwid")).unwrap();
    write(&fake.usb_dir.join("serial"), &format!("{SERIAL}\n"));
    assert!(read_erase_identity(&fake.roots, "/dev/sdz1").is_ok());
    std::fs::remove_file(fake.usb_dir.join("serial")).unwrap();
    write(&fake.disk_dir.join("diskseq"), "42\n");
    assert!(read_erase_identity(&fake.roots, "/dev/sdz1").is_ok());
}

/// Returns a SCSI VPD page 0x80: the 4-byte header, then the padded serial number.
#[cfg(target_os = "linux")]
fn write_vpd_serial(fake: &FakeSys, serial: &[u8]) {
    let mut page = vec![0, 0x80, 0, serial.len() as u8];
    page.extend_from_slice(serial);
    std::fs::write(fake.disk_dir.join("device/vpd_pg80"), page).unwrap();
}

/// Returns the serial number both sides read for the fake stick.
#[cfg(target_os = "linux")]
fn serial_read(fake: &FakeSys) -> String {
    let identity = read_erase_identity(&fake.roots, "/dev/sdz1").unwrap();
    assert_check_passes(&identity, &fake.roots);
    identity.disk.serial
}

#[cfg(target_os = "linux")]
#[test]
fn test_a_sata_disk_is_identified_by_the_serial_number_it_reports() {
    // A SATA disk without a `serial` file reports one in VPD page 0x80
    let fake = fake_sys("vpd", "sdz");
    std::fs::remove_file(fake.usb_dir.join("serial")).unwrap();
    write_vpd_serial(&fake, b"   A4258FA68258CAF6  \0");
    assert_eq!(serial_read(&fake), "A4258FA68258CAF6");

    write(&fake.usb_dir.join("serial"), &format!("{SERIAL}\n"));
    assert_eq!(serial_read(&fake), SERIAL);

    std::fs::remove_file(fake.usb_dir.join("serial")).unwrap();
    let identity = read_erase_identity(&fake.roots, "/dev/sdz1").unwrap();
    write_vpd_serial(&fake, b"S3Z9NB0K123456X");
    assert_check_refuses(&identity, &fake.roots, "serial number");
}

#[cfg(target_os = "linux")]
#[test]
fn test_udev_serial_number_is_the_last_resort() {
    let fake = fake_sys("udev", "sdz");
    std::fs::remove_file(fake.usb_dir.join("serial")).unwrap();
    // ID_SERIAL is made up from vendor and model when there's no serial number, so only ID_SERIAL_SHORT counts
    let record = fake.roots.udev.join("b1:3");
    write(
        &record,
        "S:disk/by-id/usb-Generic_Flash_Disk-0:0\nE:ID_SERIAL=Generic_Flash_Disk-0:0\n",
    );
    assert_eq!(serial_read(&fake), "");
    write(
        &record,
        "E:ID_SERIAL=Samsung_SSD_870_A4258FA68258CAF6\nE:ID_SERIAL_SHORT=A4258FA68258CAF6\n",
    );
    assert_eq!(serial_read(&fake), "A4258FA68258CAF6");

    write_vpd_serial(&fake, b"\xff\x01junk");
    assert_eq!(serial_read(&fake), "A4258FA68258CAF6");

    write_vpd_serial(&fake, b"VPD123");
    assert_eq!(serial_read(&fake), "VPD123");

    std::fs::remove_file(fake.disk_dir.join("device/vpd_pg80")).unwrap();
    let identity = read_erase_identity(&fake.roots, "/dev/sdz1").unwrap();
    write(&record, "E:ID_SERIAL_SHORT=0000AAAA\n");
    assert_check_refuses(&identity, &fake.roots, "serial number");
}

#[cfg(target_os = "linux")]
#[test]
fn test_the_check_passes_for_the_same_drive() {
    let fake = fake_sys("same", "sdz");
    let identity = fake.identity("sdz");
    assert_check_passes(&identity, &fake.roots);

    for (code, stderr) in run_check(&identity, &fake.roots, "fyndyr_partition 'sdz1'\n") {
        assert_eq!(code, 0, "{stderr}");
    }
    let whole = EraseIdentity {
        volume: None,
        ..identity
    };
    assert_check_passes(&whole, &fake.roots);
}

#[cfg(target_os = "linux")]
#[test]
fn test_the_check_refuses_a_different_drive() {
    type Change = fn(&FakeSys);
    let changes: [(&str, Change); 10] = [
        ("serial number", |fake| {
            write(&fake.usb_dir.join("serial"), "AA00000000001234\n")
        }),
        ("size", |fake| {
            write(&fake.disk_dir.join("size"), "30031872\n")
        }),
        ("device number", |fake| {
            write(&fake.disk_dir.join("dev"), "8:16\n")
        }),
        ("removable flag", |fake| {
            write(&fake.disk_dir.join("removable"), "0\n")
        }),
        ("disk sequence number", |fake| {
            write(&fake.disk_dir.join("diskseq"), "43\n")
        }),
        ("model", |fake| {
            write(&fake.disk_dir.join("device/model"), "Ultra Fit\n")
        }),
        ("sdz is gone", |fake| {
            std::fs::remove_file(fake.sys.join("class/block/sdz")).unwrap()
        }),
        ("sdz1 isn't on sdz", |fake| {
            std::fs::remove_dir_all(fake.disk_dir.join("sdz1")).unwrap()
        }),
        ("volume size", |fake| {
            write(&fake.disk_dir.join("sdz1/size"), "2048\n")
        }),
        ("is another device", |fake| {
            let node = fake.roots.dev.join("sdz");
            std::fs::remove_file(&node).unwrap();
            std::os::unix::fs::symlink("/dev/zero", node).unwrap();
        }),
    ];
    for (index, (what, change)) in changes.into_iter().enumerate() {
        let fake = fake_sys(&format!("changed-{index}"), "sdz");
        let identity = fake.identity("sdz");
        change(&fake);
        assert_check_refuses(&identity, &fake.roots, what);
        let rust = verify_erase_identity(&identity, &fake.roots).unwrap_err();
        assert!(!rust.is_empty());
    }

    let fake = fake_sys("node-gone", "sdz");
    std::fs::remove_file(fake.roots.dev.join("sdz1")).unwrap();
    assert_check_refuses(&fake.identity("sdz"), &fake.roots, "is gone");
    // After some steps ran, a change exits 4 (the drive may be partly erased)
    let fake = fake_sys("partition-elsewhere", "sdz");
    for (code, stderr) in run_check(
        &fake.identity("sdz"),
        &fake.roots,
        "fyndyr_stage=4\nfyndyr_partition 'sdz2'\necho SHOULD-NOT-RUN >&2\n",
    ) {
        assert_eq!(code, 4, "{stderr}");
        assert!(stderr.contains("sdz2 isn't on sdz"), "{stderr}");
        assert!(!stderr.contains("SHOULD-NOT-RUN"), "{stderr}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn test_the_check_reads_the_real_sysfs_as_fyndyr_does() {
    let Ok(entries) = std::fs::read_dir("/sys/class/block") else {
        return;
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            parent_disk(&format!("/dev/{name}")).as_deref() == Some(&format!("/dev/{name}"))
        })
        .filter(|name| !name.starts_with("loop") && !name.starts_with("nbd"))
        .collect();
    names.sort();
    let Some(name) = names.first() else {
        return;
    };
    let roots = DeviceRoots::default();
    let identity = match read_erase_identity(&roots, &format!("/dev/{name}")) {
        Ok(identity) => identity,
        // Without a serial, WWN or disk sequence number (kernels before 5.15), refused
        Err(reason) if reason == UNIDENTIFIABLE_DRIVE => return,
        Err(reason) => panic!("{reason}"),
    };
    assert_eq!(identity.disk.name, *name);
    assert_check_passes(&identity, &roots);
    let other = EraseIdentity {
        disk: DiskIdentity {
            serial: format!("{}-other", identity.disk.serial),
            ..identity.disk.clone()
        },
        ..identity
    };
    assert_check_refuses(&other, &roots, "serial number");
}

#[test]
fn test_the_script_checks_the_drive_before_it_touches_anything() {
    for scheme in EraseScheme::ALL {
        for format in EraseFormat::ALL {
            let plan = plan_erase_on(
                Platform::Linux,
                &request(usb(), "X", format, scheme),
                &ALL,
                MOUNTS,
            )
            .unwrap();
            let script = erase_script(&plan);
            let lines: Vec<&str> = script.lines().collect();
            let first_check = lines
                .iter()
                .position(|line| *line == "fyndyr_disk")
                .unwrap();
            assert_eq!(lines[first_check + 1], "fyndyr_volume");
            assert_eq!(lines[first_check + 2], "fyndyr_stage=4");

            for value in ["'8:16'", "'125045424'", "'7'", "'4C530001231115118412'"] {
                assert!(script.contains(value), "{value}");
            }
            let destructive = |line: &str| {
                ["udisksctl unmount", "wipefs", "sfdisk", "'mkfs."]
                    .iter()
                    .any(|command| line.contains(command))
            };
            let first_step = lines.iter().position(|line| destructive(line)).unwrap();
            assert!(first_check < first_step, "{scheme:?}\n{script}");

            let mut partitioned = false;
            for (index, line) in lines.iter().enumerate().skip(first_step) {
                if !destructive(line) {
                    continue;
                }
                let before = &lines[..index];
                if partitioned {
                    assert_eq!(before[before.len() - 1], "fyndyr_partition 'sdb1'");
                    assert_eq!(before[before.len() - 2], "fyndyr_disk");
                } else if scheme.whole_disk() {
                    assert_eq!(before[before.len() - 1], "fyndyr_disk", "{line}");
                } else {
                    assert_eq!(before[before.len() - 1], "fyndyr_volume", "{line}");
                    assert_eq!(before[before.len() - 2], "fyndyr_disk", "{line}");
                }
                partitioned |= line.contains("sfdisk");
            }
            assert_eq!(partitioned, scheme.whole_disk());
        }
    }
}

#[test]
fn test_a_plan_is_only_made_for_the_drive_that_was_identified() {
    let mut other = request(usb(), "X", EraseFormat::ExFat, EraseScheme::LeaveAsIs);
    *other.identity = identity_of(&sd_card());
    assert!(plan(&other).unwrap_err().contains("checked which drive"));
    let mut unchecked = request(usb(), "X", EraseFormat::ExFat, EraseScheme::Mbr);
    *unchecked.identity = EraseIdentity::default();
    assert!(plan(&unchecked).is_err());

    let mut wrong_volume = request(usb(), "X", EraseFormat::ExFat, EraseScheme::LeaveAsIs);
    wrong_volume.identity.volume = None;
    assert!(plan(&wrong_volume).is_err());
}

#[test]
fn test_a_changed_drive_reads_plainly() {
    let outcome = |code, output: &str| CommandOutcome {
        code,
        output: output.into(),
    };
    let marker = "fyndyr: the drive changed (serial number)\n";
    assert_eq!(
        describe_erase_failure("USB", &outcome(Some(3), marker)),
        DRIVE_CHANGED_WHILE_WAITING
    );
    assert_eq!(
        DRIVE_CHANGED_WHILE_WAITING,
        "The drive changed while waiting for your password. Nothing was erased."
    );
    let during = describe_erase_failure("USB", &outcome(Some(4), marker));
    assert!(during.contains("partly erased"), "{during}");
    // An exit 3 from some other program isn't mistaken for it
    assert!(!describe_erase_failure("USB", &outcome(Some(3), "mkfs failed\n")).contains("changed"));
}

/// Returns a local host listing `drive`.
#[cfg(target_os = "linux")]
fn local_listing(drive: Drive) -> Host {
    Host {
        drives: vec![root(), internal(), drive.clone()],
        ..local_with(drive)
    }
}

#[cfg(target_os = "linux")]
#[test]
fn test_erase_is_not_asked_for_a_drive_that_cant_be_identified() {
    let stick = Drive {
        name: "/dev/sdz1".into(),
        ..usb()
    };
    let mut model = model_with(local_listing(stick.clone()));
    // Empty sysfs: the stick was pulled while the sheet was open
    let empty = Path::new(env!("CARGO_TARGET_TMPDIR")).join("erase-identity/empty");
    std::fs::create_dir_all(&empty).unwrap();
    model.device_roots = DeviceRoots {
        sys: empty.clone(),
        dev: empty.clone(),
        udev: empty,
    };
    model.erase_sheet = Some(EraseSheet::new(stick, &ALL));
    let _ = update_disk(DiskMessage::EraseSubmit, &mut model);
    assert!(model.confirm_dialog.is_none());
    assert!(model.erase_sheet.is_none());
    let toast = &model.toasts.items()[0];
    assert_eq!(toast.kind, ToastKind::Error);
    assert!(toast.body.contains("/dev/sdz"), "{}", toast.body);
    assert_eq!(model.disk_action, None);
}

#[cfg(target_os = "linux")]
#[test]
fn test_erase_is_not_asked_for_a_drive_with_nothing_unique() {
    let fake = fake_sys("anonymous-sheet", "sdz");
    std::fs::remove_file(fake.usb_dir.join("serial")).unwrap();
    std::fs::remove_file(fake.disk_dir.join("diskseq")).unwrap();
    let stick = Drive {
        name: "/dev/sdz1".into(),
        ..usb()
    };
    let mut model = model_with(local_listing(stick.clone()));
    model.device_roots = fake.roots;
    model.erase_sheet = Some(EraseSheet::new(stick, &ALL));
    let _ = update_disk(DiskMessage::EraseSubmit, &mut model);
    assert!(model.confirm_dialog.is_none(), "Erase must not be offered");
    assert_eq!(model.disk_action, None);
    let toast = &model.toasts.items()[0];
    assert_eq!(toast.kind, ToastKind::Error);
    assert_eq!(toast.title, "Couldn\u{2019}t erase \u{201c}USB\u{201d}");
    assert_eq!(
        toast.body,
        "Fyndyr can\u{2019}t safely identify this drive, so it won\u{2019}t erase it."
    );
}

#[cfg(target_os = "linux")]
#[test]
fn test_erase_never_starts_when_the_drive_changed_after_the_question() {
    let fake = fake_sys("swapped", "sdz");
    let stick = Drive {
        name: "/dev/sdz1".into(),
        ..usb()
    };
    let mut model = model_with(local_listing(stick.clone()));
    model.device_roots = fake.roots.clone();
    model.erase_sheet = Some(EraseSheet::new(stick, &ALL));
    let _ = update_disk(DiskMessage::EraseSubmit, &mut model);
    let request = match model.confirm_dialog.take().map(|dialog| dialog.action) {
        Some(ConfirmAction::Erase(request)) => request,
        other => panic!("{other:?}"),
    };
    assert_eq!(*request.identity, fake.identity("sdz"));
    // Another stick in the same slot: same name, different serial and size
    write(&fake.usb_dir.join("serial"), "AA00000000001234\n");
    write(&fake.disk_dir.join("size"), "30031872\n");
    let _ = run_erase_request(request, &mut model);
    assert_eq!(model.disk_action, None, "nothing may run");
    let toast = &model.toasts.items()[0];
    assert_eq!(toast.kind, ToastKind::Error);
    assert_eq!(toast.title, "Couldn\u{2019}t erase \u{201c}USB\u{201d}");
    assert_eq!(
        toast.body,
        "The drive changed after you chose Erase. Nothing was erased."
    );
}
