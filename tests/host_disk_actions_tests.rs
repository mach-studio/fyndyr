use fyndyr::app::message::DiskMessage;
use fyndyr::app::model::Fyndyr;
use fyndyr::hosts::connection::HostConnection;
use fyndyr::hosts::disk_actions::{
    describe_failure, device_path, first_aid_verdict, is_system_mount, plan_commands,
    plan_commands_on, resolve_on_path, run_commands, CommandOutcome, DiskAction, DiskActions,
    FirstAidVerdict, Platform, Tools,
};
use fyndyr::hosts::drive::Drive;
use fyndyr::hosts::host::Host;
use fyndyr::message_handlers::disk::{remember_mount_state, selected_disk_actions, update_disk};
use fyndyr::message_handlers::host::{
    merge_unmounted_drives, prefer_mounted_twins, reselected_drive,
};
use fyndyr::ui::confirm_dialog::state::{ConfirmAction, ConfirmDialog};
use fyndyr::ui::host::drive_info_overlay::{drive_info_rows, drive_more_rows};
use fyndyr::ui::host::info::DriveInfo;
use fyndyr::ui::info::overlay::InfoOverlay;
use fyndyr::ui::sidebar::selection::SidebarSelection;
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

fn unmounted(drive: Drive) -> Drive {
    Drive {
        unmounted: true,
        ..drive
    }
}

const UDISKS: Tools = Tools {
    udisksctl: true,
    diskutil: false,
    pkexec: true,
    sudo: true,
    root: false,
    graphical: false,
};

const BARE: Tools = Tools {
    udisksctl: false,
    diskutil: false,
    pkexec: false,
    sudo: false,
    root: false,
    graphical: false,
};

/// Returns a Mac target: diskutil, no udisks.
const MAC: Tools = Tools {
    udisksctl: false,
    diskutil: true,
    pkexec: false,
    sudo: true,
    root: false,
    graphical: false,
};

fn argv(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| part.to_string()).collect()
}

/// Returns the toolbar as Linux sees it, whatever platform the test runs on.
fn on_linux(drive: &Drive, listed: bool, is_local: bool, busy: bool) -> DiskActions {
    DiskActions::for_drive_on(Platform::Linux, drive, listed, is_local, busy)
}

fn on_mac(drive: &Drive, listed: bool, is_local: bool, busy: bool) -> DiskActions {
    DiskActions::for_drive_on(Platform::MacOs, drive, listed, is_local, busy)
}

fn plan_linux(action: DiskAction, drive: &Drive, tools: Tools) -> Result<Vec<Vec<String>>, String> {
    plan_commands_on(Platform::Linux, action, drive, tools)
}

/// Returns a USB stick as sysinfo lists it on a Mac: by label, under /Volumes.
fn mac_usb() -> Drive {
    Drive {
        name: "USB".into(),
        mount_point: "/Volumes/USB".into(),
        file_system: "msdos".into(),
        drive_type: "Removable".into(),
        is_removable: true,
        ..Drive::default()
    }
}

fn mac_root() -> Drive {
    Drive {
        name: "Macintosh HD".into(),
        mount_point: "/".into(),
        file_system: "apfs".into(),
        drive_type: "Root".into(),
        ..Drive::default()
    }
}

#[test]
fn test_a_mounted_usb_stick_offers_everything_but_mount() {
    let actions = on_linux(&usb(), true, true, false);
    assert_eq!(
        actions,
        DiskActions {
            first_aid: true,
            erase: true,
            mount: false,
            unmount: true,
            eject: true,
            info: true,
        }
    );
}

#[test]
fn test_an_unmounted_volume_offers_mount_instead_of_unmount() {
    let actions = on_linux(&unmounted(usb()), true, true, false);
    assert!(actions.mount);
    assert!(!actions.unmount);
    assert!(actions.eject, "an unmounted stick can still be powered off");
}

#[test]
fn test_the_root_volume_is_only_checked_never_unmounted_or_ejected() {
    let actions = on_linux(&root(), true, true, false);
    assert!(actions.first_aid);
    assert!(actions.info);
    assert!(!actions.unmount);
    assert!(!actions.eject);
    assert!(!actions.mount);
}

#[test]
fn test_an_internal_volume_can_be_unmounted_but_not_ejected() {
    let actions = on_linux(&data(), true, true, false);
    assert!(actions.unmount);
    assert!(!actions.eject);
}

#[test]
fn test_remote_volumes_only_offer_info() {
    let actions = on_linux(&usb(), true, false, false);
    assert_eq!(
        actions,
        DiskActions {
            info: true,
            ..DiskActions::default()
        }
    );
}

#[test]
fn test_nothing_applies_without_a_listed_volume() {
    assert_eq!(
        on_linux(&Drive::default(), false, true, false),
        DiskActions::default()
    );
}

#[test]
fn test_one_action_at_a_time() {
    let actions = on_linux(&usb(), true, true, true);
    assert!(actions.info);
    assert!(!actions.unmount && !actions.eject && !actions.first_aid && !actions.mount);
}

#[test]
fn test_a_volume_without_a_device_cant_be_checked_or_mounted() {
    let named = Drive {
        name: "Backup".into(),
        ..unmounted(data())
    };
    let actions = on_linux(&named, true, true, false);
    assert!(!actions.first_aid);
    assert!(!actions.mount);
}

// Mount, Unmount and First Aid are Linux-only; a Mac keeps Eject and Info

#[test]
fn test_a_mounted_usb_stick_on_a_mac_only_ejects() {
    for drive in [mac_usb(), usb()] {
        assert_eq!(
            on_mac(&drive, true, true, false),
            DiskActions {
                eject: true,
                info: true,
                ..DiskActions::default()
            },
            "{drive:?}"
        );
    }
}

#[test]
fn test_an_unmounted_volume_on_a_mac_never_offers_mount() {
    let actions = on_mac(&unmounted(usb()), true, true, false);
    assert!(!actions.mount && !actions.unmount && !actions.first_aid);
    assert!(actions.eject && actions.info);

    let actions = on_mac(&unmounted(mac_usb()), true, true, false);
    assert!(!actions.mount && !actions.unmount && !actions.first_aid);
    assert!(!actions.eject);
    assert!(actions.info);
}

#[test]
fn test_the_mac_system_volume_only_offers_info() {
    assert_eq!(
        on_mac(&mac_root(), true, true, false),
        DiskActions {
            info: true,
            ..DiskActions::default()
        }
    );
}

#[test]
fn test_an_internal_volume_on_a_mac_offers_only_info() {
    let actions = on_mac(&data(), true, true, false);
    assert!(!actions.unmount && !actions.first_aid && !actions.eject);
    assert!(actions.info);
}

#[test]
fn test_a_mac_follows_the_remote_and_busy_rules_too() {
    assert_eq!(
        on_mac(&mac_usb(), true, false, false),
        DiskActions {
            info: true,
            ..DiskActions::default()
        }
    );
    assert!(!on_mac(&mac_usb(), true, true, true).eject);
    assert_eq!(
        on_mac(&Drive::default(), false, true, false),
        DiskActions::default()
    );
}

#[test]
fn test_only_linux_supports_mount_unmount_and_first_aid() {
    assert!(Platform::Linux.supports_volume_mount_actions());
    assert!(!Platform::MacOs.supports_volume_mount_actions());
    assert_eq!(
        Platform::current().supports_volume_mount_actions(),
        !cfg!(target_os = "macos")
    );
}

#[test]
fn test_this_build_uses_its_own_platform() {
    for drive in [usb(), unmounted(usb()), root(), data(), mac_usb()] {
        let expected = if cfg!(target_os = "macos") {
            on_mac(&drive, true, true, false)
        } else {
            on_linux(&drive, true, true, false)
        };
        assert_eq!(DiskActions::for_drive(&drive, true, true, false), expected);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn test_this_mac_build_never_mounts_unmounts_or_checks() {
    let actions = DiskActions::for_drive(&mac_usb(), true, true, false);
    assert!(!actions.mount && !actions.unmount && !actions.first_aid);
    assert!(actions.eject && actions.info);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn test_this_linux_build_offers_unmount_and_first_aid() {
    let actions = DiskActions::for_drive(&usb(), true, true, false);
    assert!(actions.unmount && actions.first_aid && actions.eject);
    assert!(DiskActions::for_drive(&unmounted(usb()), true, true, false).mount);
}

#[test]
fn test_device_paths() {
    assert_eq!(device_path(&usb()).as_deref(), Some("/dev/sdb1"));
    let bare = Drive {
        name: "sdc1".into(),
        ..Drive::default()
    };
    assert_eq!(device_path(&bare).as_deref(), Some("/dev/sdc1"));
    let named = Drive {
        name: "Macintosh HD".into(),
        ..Drive::default()
    };
    assert_eq!(device_path(&named), None);
}

#[test]
fn test_system_mounts() {
    for mount_point in [
        "/",
        "/boot",
        "/boot/efi",
        "/home",
        "/var/lib/docker",
        "/snap/core/1",
    ] {
        assert!(is_system_mount(mount_point), "{mount_point}");
    }
    for mount_point in [
        "/run/media/kenny/USB",
        "/media/usb",
        "/mnt/data",
        "/Volumes/Backup",
        "",
    ] {
        assert!(!is_system_mount(mount_point), "{mount_point:?}");
    }
}

#[test]
fn test_udisksctl_is_preferred() {
    assert_eq!(
        plan_linux(DiskAction::Unmount, &usb(), UDISKS).unwrap(),
        vec![argv(&["udisksctl", "unmount", "-b", "/dev/sdb1"])]
    );
    assert_eq!(
        plan_linux(DiskAction::Mount, &unmounted(usb()), UDISKS).unwrap(),
        vec![argv(&["udisksctl", "mount", "-b", "/dev/sdb1"])]
    );
    assert_eq!(
        plan_linux(DiskAction::Eject, &usb(), UDISKS).unwrap(),
        vec![
            argv(&["udisksctl", "unmount", "-b", "/dev/sdb1"]),
            argv(&["udisksctl", "power-off", "-b", "/dev/sdb1"]),
        ]
    );

    assert_eq!(
        plan_linux(DiskAction::Eject, &unmounted(usb()), UDISKS).unwrap(),
        vec![argv(&["udisksctl", "power-off", "-b", "/dev/sdb1"])]
    );
}

#[test]
fn test_plain_mount_umount_and_eject_without_udisks() {
    assert_eq!(
        plan_linux(DiskAction::Unmount, &usb(), BARE).unwrap(),
        vec![argv(&["umount", "/run/media/kenny/USB"])]
    );
    assert_eq!(
        plan_linux(DiskAction::Mount, &unmounted(usb()), BARE).unwrap(),
        vec![argv(&["mount", "/dev/sdb1"])]
    );
    assert_eq!(
        plan_linux(DiskAction::Eject, &usb(), BARE).unwrap(),
        vec![
            argv(&["umount", "/run/media/kenny/USB"]),
            argv(&["eject", "/dev/sdb1"]),
        ]
    );
}

#[test]
fn test_unmount_never_forces() {
    for tools in [UDISKS, BARE] {
        for command in plan_linux(DiskAction::Unmount, &usb(), tools).unwrap() {
            assert!(
                !command
                    .iter()
                    .any(|arg| arg == "-f" || arg == "--force" || arg == "-l"),
                "{command:?}"
            );
        }
    }
}

#[test]
fn test_first_aid_only_reads_and_asks_politely_for_root() {
    // Absolute path so pkexec still finds fsck after PATH is sanitized
    let fsck =
        resolve_on_path("fsck").unwrap_or_else(|| std::path::PathBuf::from("/usr/sbin/fsck"));
    let fsck = fsck.to_string_lossy();
    assert_eq!(
        plan_linux(DiskAction::FirstAid, &usb(), UDISKS).unwrap(),
        vec![argv(&["pkexec", &fsck, "-n", "/dev/sdb1"])]
    );
    let desktop = Tools {
        graphical: true,
        ..UDISKS
    };
    assert_eq!(
        plan_linux(DiskAction::FirstAid, &usb(), desktop).unwrap(),
        vec![argv(&[
            "pkexec",
            "--disable-internal-agent",
            &fsck,
            "-n",
            "/dev/sdb1"
        ])],
        "a desktop session must not ask for the password on the terminal"
    );
    let sudo_only = Tools {
        pkexec: false,
        ..UDISKS
    };
    assert_eq!(
        plan_linux(DiskAction::FirstAid, &usb(), sudo_only).unwrap(),
        vec![argv(&["sudo", "-n", &fsck, "-n", "/dev/sdb1"])],
        "sudo must never wait for a password on a terminal"
    );
    let root = Tools {
        root: true,
        ..UDISKS
    };
    assert_eq!(
        plan_linux(DiskAction::FirstAid, &usb(), root).unwrap(),
        vec![argv(&[&fsck, "-n", "/dev/sdb1"])]
    );
    let none = Tools {
        pkexec: false,
        sudo: false,
        root: false,
        ..UDISKS
    };
    assert!(
        plan_linux(DiskAction::FirstAid, &usb(), none)
            .unwrap_err()
            .contains("pkexec"),
        "never run bare fsck without root"
    );
}

#[test]
fn test_a_volume_without_a_device_has_no_commands() {
    let named = Drive {
        name: "Backup".into(),
        ..unmounted(data())
    };
    assert!(plan_linux(DiskAction::Mount, &named, UDISKS).is_err());
    assert!(plan_linux(DiskAction::Unmount, &unmounted(usb()), UDISKS).is_err());
}

#[test]
fn test_a_mac_refuses_mount_unmount_and_first_aid() {
    for action in [DiskAction::Mount, DiskAction::Unmount, DiskAction::FirstAid] {
        for (drive, tools) in [
            (mac_usb(), MAC),
            (unmounted(mac_usb()), MAC),
            (usb(), MAC),
            (usb(), UDISKS),
        ] {
            let refused = plan_commands_on(Platform::MacOs, action, &drive, tools);
            assert!(
                matches!(&refused, Err(reason) if reason.contains("Linux")),
                "{action:?} {drive:?}: {refused:?}"
            );
        }
    }
}

#[test]
fn test_a_mac_ejects_with_diskutil_by_mount_point() {
    assert_eq!(
        plan_commands_on(Platform::MacOs, DiskAction::Eject, &mac_usb(), MAC).unwrap(),
        vec![argv(&["diskutil", "eject", "/Volumes/USB"])]
    );

    assert_eq!(
        plan_commands_on(Platform::MacOs, DiskAction::Eject, &usb(), MAC).unwrap(),
        vec![argv(&["diskutil", "eject", "/dev/sdb1"])]
    );

    assert!(plan_commands_on(
        Platform::MacOs,
        DiskAction::Eject,
        &unmounted(mac_usb()),
        MAC
    )
    .is_err());
}

#[test]
fn test_this_build_plans_for_its_own_platform() {
    let unmount = plan_commands(DiskAction::Unmount, &usb(), UDISKS);
    assert_eq!(unmount.is_ok(), !cfg!(target_os = "macos"), "{unmount:?}");
    assert!(plan_commands(DiskAction::Eject, &usb(), UDISKS).is_ok());
}

fn outcome(code: Option<i32>, output: &str) -> CommandOutcome {
    CommandOutcome {
        code,
        output: output.into(),
    }
}

#[test]
fn test_first_aid_verdicts() {
    assert_eq!(
        first_aid_verdict(&outcome(Some(0), "/dev/sdb1: 12/3456 files")),
        FirstAidVerdict::Clean
    );
    assert!(matches!(
        first_aid_verdict(&outcome(Some(4), "Free blocks count wrong\n/dev/sdb1: ********** WARNING")),
        FirstAidVerdict::ProblemsFound(detail) if detail.contains("WARNING")
    ));
    assert!(matches!(
        first_aid_verdict(&outcome(
            Some(126),
            "Error executing command as another user: Not authorized"
        )),
        FirstAidVerdict::NotChecked(_)
    ));
    assert!(matches!(
        first_aid_verdict(&outcome(Some(1), "sudo: a password is required")),
        FirstAidVerdict::NotChecked(_)
    ));
    assert!(matches!(
        first_aid_verdict(&outcome(
            Some(8),
            "fsck.ext4: Permission denied while trying to open /dev/sdb1"
        )),
        FirstAidVerdict::NotChecked(_)
    ));
    assert!(matches!(
        first_aid_verdict(&outcome(Some(8), "You need to be a super user to run fsck.")),
        FirstAidVerdict::NotChecked(reason) if reason.contains("administrator password")
    ));
    assert!(matches!(
        first_aid_verdict(&outcome(None, "")),
        FirstAidVerdict::NotChecked(_)
    ));
}

#[test]
fn test_btrfs_and_xfs_are_not_checked_by_fsck() {
    let xfs = "If you wish to check the consistency of an XFS filesystem or\n\
               repair a damaged filesystem, see xfs_repair(8).";
    assert!(matches!(
        first_aid_verdict(&outcome(Some(0), xfs)),
        FirstAidVerdict::NotChecked(_)
    ));
}

#[test]
fn test_a_busy_volume_says_so_and_isnt_forced() {
    let busy = outcome(
        Some(1),
        "Error unmounting /dev/sdb1: GDBus.Error:org.freedesktop.UDisks2.Error.DeviceBusy: \
         Error unmounting /dev/sdb1: target is busy",
    );
    let message = describe_failure(DiskAction::Unmount, "USB", &busy);
    assert!(message.contains("in use"), "{message}");
    let late = describe_failure(DiskAction::Eject, "USB", &outcome(None, ""));
    assert!(late.contains("didn\u{2019}t finish"), "{late}");
    let other = describe_failure(
        DiskAction::Mount,
        "USB",
        &outcome(Some(32), "mount: wrong fs type"),
    );
    assert_eq!(other, "mount: wrong fs type");
}

#[cfg(unix)]
#[test]
fn test_commands_run_in_turn_until_one_fails() {
    let ran = run_commands(
        DiskAction::Unmount,
        &[
            argv(&["sh", "-c", "echo first"]),
            argv(&["sh", "-c", "echo boom >&2; exit 3"]),
            argv(&["sh", "-c", "echo never"]),
        ],
    )
    .unwrap();
    assert_eq!(ran.code, Some(3));
    assert_eq!(ran.output, "boom");
    assert!(run_commands(DiskAction::Mount, &[argv(&["fyndyr-no-such-program"])]).is_err());
}

#[test]
fn test_an_unmounted_volume_stays_until_mounted_or_ejected() {
    let mut remembered = Vec::new();
    remember_mount_state(DiskAction::Unmount, &usb(), &mut remembered);
    assert_eq!(remembered, vec![unmounted(usb())]);

    let mut drives = vec![root()];
    merge_unmounted_drives(&mut drives, &mut remembered);
    assert_eq!(drives, vec![root(), unmounted(usb())]);

    assert_eq!(reselected_drive(&drives, &usb()), unmounted(usb()));

    let mut drives = vec![root(), usb()];
    merge_unmounted_drives(&mut drives, &mut remembered);
    assert_eq!(drives, vec![root(), usb()]);
    assert!(remembered.is_empty());

    remember_mount_state(DiskAction::Unmount, &usb(), &mut remembered);
    remember_mount_state(DiskAction::Eject, &unmounted(usb()), &mut remembered);
    assert!(remembered.is_empty());
}

#[test]
fn test_an_unmounted_twin_loses_to_the_mounted_volume() {
    // After Erase, lsblk can still report /dev/sdb1 as unmounted while sysinfo has it mounted under the new name.
    // Open, Unmount and Eject must use the mounted row.
    let mounted = Drive {
        mount_point: "/run/media/kenny/MOVIE".into(),
        label: "MOVIE".into(),
        file_system: "exfat".into(),
        ..usb()
    };
    let mut drives = vec![unmounted(usb()), mounted.clone()];
    prefer_mounted_twins(&mut drives);
    assert_eq!(drives, vec![mounted.clone()]);
    assert_eq!(reselected_drive(&drives, &usb()), mounted);
}

#[test]
fn test_reload_selects_the_first_volume_when_the_old_one_is_gone() {
    assert_eq!(reselected_drive(&[root(), data()], &usb()), root());
    assert_eq!(reselected_drive(&[], &usb()), Drive::default());
}

#[test]
fn test_drive_info_rows_read_like_disk_utility() {
    let info = DriveInfo {
        host: "studio".into(),
        is_local: true,
        drive: usb(),
    };
    let rows = drive_info_rows(&info);
    let value = |label: &str| {
        rows.iter()
            .chain(drive_more_rows(&info).iter())
            .find(|(l, _)| *l == label)
            .map(|(_, v)| v.clone())
            .unwrap()
    };
    assert_eq!(value("Mount Point:"), "/run/media/kenny/USB");
    assert_eq!(value("File System:"), "vfat");
    assert_eq!(value("Device:"), "/dev/sdb1");
    assert_eq!(value("Connection:"), "External");
    assert_eq!(value("Removable:"), "Yes");

    let gone = DriveInfo {
        drive: unmounted(usb()),
        ..info
    };
    assert!(drive_info_rows(&gone).contains(&("Mount Point:", "Not mounted".to_string())));
}

#[test]
fn test_first_aid_asks_first_and_is_not_destructive() {
    let dialog = ConfirmDialog::first_aid(usb());
    assert!(!dialog.destructive);
    assert!(dialog.title.contains("USB"));
    assert!(matches!(dialog.action, ConfirmAction::FirstAid(drive) if drive == usb()));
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

fn local_with_usb() -> Host {
    Host {
        name: "studio".into(),
        ip: "127.0.0.1".into(),
        active_drive: usb(),
        drives: vec![root(), usb()],
        ..Default::default()
    }
}

#[test]
fn test_the_toolbar_follows_the_selected_volume() {
    let model = model_with(local_with_usb());
    assert!(selected_disk_actions(&model).eject);

    let mut host = local_with_usb();
    host.active_drive = root();
    let model = model_with(host);
    assert!(!selected_disk_actions(&model).eject);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn test_first_aid_message_opens_its_question() {
    let mut model = model_with(local_with_usb());
    let _ = update_disk(DiskMessage::FirstAid { drive: usb() }, &mut model);
    assert!(matches!(
        model.confirm_dialog.as_ref().map(|dialog| &dialog.action),
        Some(ConfirmAction::FirstAid(_))
    ));
}

/// Stale toolbar clicks on a Mac run and ask nothing.
#[cfg(target_os = "macos")]
#[test]
fn test_a_mac_ignores_mount_unmount_and_first_aid_messages() {
    let mut model = model_with(local_with_usb());
    for action in [DiskAction::Mount, DiskAction::Unmount, DiskAction::FirstAid] {
        let _ = update_disk(
            DiskMessage::Run {
                action,
                drive: usb(),
            },
            &mut model,
        );
        assert_eq!(model.disk_action, None);
    }
    let _ = update_disk(DiskMessage::FirstAid { drive: usb() }, &mut model);
    assert!(model.confirm_dialog.is_none());
    assert!(model.toasts.items().is_empty());
}

#[test]
fn test_info_message_opens_the_volume_panel() {
    let mut model = model_with(local_with_usb());
    let _ = update_disk(DiskMessage::Info { drive: usb() }, &mut model);
    assert!(matches!(
        &model.info_overlay,
        Some(InfoOverlay::Drive(info)) if info.drive == usb() && info.is_local
    ));
}

#[test]
fn test_remote_hosts_never_run_disk_actions() {
    let mut host = local_with_usb();
    host.ip = "10.0.0.5".into();
    let mut model = model_with(host);
    model.selected_sidebar = SidebarSelection::RemoteHost(uuid_like());
    for action in [DiskAction::Unmount, DiskAction::Eject, DiskAction::FirstAid] {
        let _ = update_disk(
            DiskMessage::Run {
                action,
                drive: usb(),
            },
            &mut model,
        );
        assert_eq!(model.disk_action, None);
    }
    let _ = update_disk(DiskMessage::FirstAid { drive: usb() }, &mut model);
    assert!(model.confirm_dialog.is_none());
    assert!(model.toasts.items().is_empty());
}

#[test]
fn test_actions_skip_the_root_volume_even_if_asked() {
    let mut model = model_with(local_with_usb());
    let _ = update_disk(
        DiskMessage::Run {
            action: DiskAction::Unmount,
            drive: root(),
        },
        &mut model,
    );
    assert_eq!(model.disk_action, None);
    assert!(model.toasts.items().is_empty());
}

#[test]
fn test_a_failed_unmount_reports_and_frees_the_toolbar() {
    let mut model = model_with(local_with_usb());
    model.disk_action = Some(DiskAction::Unmount);
    let _ = update_disk(
        DiskMessage::Finished {
            action: DiskAction::Unmount,
            drive: usb(),
            notice: 0,
            result: Ok(outcome(
                Some(1),
                "umount: /run/media/kenny/USB: target is busy.",
            )),
        },
        &mut model,
    );
    assert_eq!(model.disk_action, None);
    assert!(model.unmounted_drives.is_empty());
    let toast = model.toasts.items().last().unwrap();
    assert!(toast.body.contains("in use"), "{}", toast.body);
}

#[test]
fn test_a_finished_unmount_keeps_the_volume_to_mount_again() {
    let mut model = model_with(local_with_usb());
    model.disk_action = Some(DiskAction::Unmount);
    let _ = update_disk(
        DiskMessage::Finished {
            action: DiskAction::Unmount,
            drive: usb(),
            notice: 0,
            result: Ok(outcome(Some(0), "Unmounted /dev/sdb1.")),
        },
        &mut model,
    );
    assert_eq!(model.disk_action, None);
    assert_eq!(model.unmounted_drives, vec![unmounted(usb())]);
}

fn uuid_like() -> uuid::Uuid {
    uuid::Uuid::nil()
}
