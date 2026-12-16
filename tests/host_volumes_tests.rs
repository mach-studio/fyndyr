use fyndyr::hosts::drive::Drive;
use fyndyr::message_handlers::host::{neighbouring_drive, DriveStep};

fn drive(name: &str, mount_point: &str, drive_type: &str) -> Drive {
    Drive {
        name: name.into(),
        mount_point: mount_point.into(),
        drive_type: drive_type.into(),
        ..Drive::default()
    }
}

#[test]
fn test_a_mounted_volume_is_named_after_its_folder() {
    assert_eq!(
        drive("disk6s1", "/Volumes/Backup", "Data").volume_label(),
        "Backup"
    );
    assert_eq!(
        drive("sdb1", "/media/kenny/USB STICK", "Data").volume_label(),
        "USB STICK"
    );
    assert_eq!(
        drive("sdc1", "/run/media/kenny/Photos", "Data").volume_label(),
        "Photos"
    );
    assert_eq!(
        drive("sdd1", "/mnt/archive", "Data").volume_label(),
        "archive"
    );
}

#[test]
fn test_a_local_volume_keeps_its_own_name() {
    assert_eq!(
        drive("Macintosh HD", "/", "Root").volume_label(),
        "Macintosh HD"
    );
}

#[test]
fn test_an_unmounted_volume_is_named_from_its_filesystem_label() {
    let stick = Drive {
        name: "/dev/sdb1".into(),
        label: "USB STICK".into(),
        drive_type: "Removable".into(),
        ..Drive::default()
    };
    assert_eq!(stick.volume_label(), "USB STICK");

    let mounted = Drive {
        mount_point: "/run/media/kenny/Photos".into(),
        ..stick
    };
    assert_eq!(mounted.volume_label(), "Photos");
}

#[test]
fn test_a_device_without_a_volume_name_shows_the_device() {
    assert_eq!(drive("disk3s1s1", "/", "Root").volume_label(), "disk3s1s1");
    assert_eq!(
        drive("/dev/nvme0n1p2", "/", "Root").volume_label(),
        "nvme0n1p2"
    );
    assert_eq!(drive("sda1", "/boot", "Boot").volume_label(), "sda1");
}

#[test]
fn test_the_home_mount_is_called_home() {
    assert_eq!(drive("sda3", "/home/kenny", "Home").volume_label(), "Home");
}

#[test]
fn test_the_device_id_drops_dev() {
    assert_eq!(drive("/dev/sda1", "/", "Root").device_id(), "sda1");
    assert_eq!(drive("", "/", "Root").device_id(), "Root");
    assert_eq!(drive("", "/", "").device_id(), "Disk");
}

#[test]
fn test_arrows_step_through_the_volumes_and_stop_at_the_ends() {
    let drives = vec![
        drive("disk3s1s1", "/", "Root"),
        drive("disk6s1", "/Volumes/USB", "Data"),
        drive("disk7s1", "/Volumes/Backup", "Data"),
    ];
    let next = |current: &Drive| neighbouring_drive(&drives, current, DriveStep::Next);
    let previous = |current: &Drive| neighbouring_drive(&drives, current, DriveStep::Previous);

    assert_eq!(next(&drives[0]), Some(&drives[1]));
    assert_eq!(next(&drives[2]), Some(&drives[2]));
    assert_eq!(previous(&drives[1]), Some(&drives[0]));
    assert_eq!(previous(&drives[0]), Some(&drives[0]));

    assert_eq!(next(&Drive::default()), Some(&drives[0]));
    assert_eq!(
        neighbouring_drive(&[], &Drive::default(), DriveStep::Next),
        None
    );
}

fn typed(drive_type: &str, kind: &str) -> Drive {
    Drive {
        drive_type: drive_type.into(),
        kind: kind.into(),
        ..Drive::default()
    }
}

#[test]
fn test_the_type_joins_the_drive_type_and_kind() {
    assert_eq!(typed("Root", "SSD").type_description(), "Root SSD");
    assert_eq!(
        typed("Removable", "HDD").type_description(),
        "Removable HDD"
    );
    assert_eq!(typed("Physical", "HDD").type_description(), "Physical HDD");
}

#[test]
fn test_a_missing_or_unknown_kind_leaves_the_drive_type() {
    assert_eq!(typed("Home", "").type_description(), "Home");
    assert_eq!(typed("Data", "Unknown(-1)").type_description(), "Data");
    assert_eq!(typed("Boot", "Unknown").type_description(), "Boot");
}

#[test]
fn test_without_a_drive_type_the_kind_is_used() {
    assert_eq!(typed("", "SSD").type_description(), "SSD");
    assert_eq!(typed("", "").type_description(), "");
}

mod open_drive_keeps_view_mode {
    use super::drive;
    use fyndyr::app::model::Fyndyr;
    use fyndyr::message_handlers::host::open_drive;
    use fyndyr::ui::path::column::directory_column::DirectoryColumn;
    use fyndyr::ui::path::path_type::PathType;
    use fyndyr::ui::sidebar::selection::SidebarSelection;
    use std::path::PathBuf;
    use std::sync::Once;

    fn host_view(path_type: PathType) -> Fyndyr {
        static DATA_HOME: Once = Once::new();
        DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
        Fyndyr {
            selected_sidebar: SidebarSelection::Host,
            path_type,
            directory_columns: vec![DirectoryColumn {
                path: PathBuf::from("/somewhere/else"),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn test_opening_a_volume_keeps_each_view_mode() {
        let root = env!("CARGO_TARGET_TMPDIR");
        for path_type in [PathType::List, PathType::Icon, PathType::Column] {
            let mut model = host_view(path_type);
            let _ = open_drive(drive("disk1", root, "Data"), &mut model);
            assert_eq!(model.path_type, path_type);
            assert_eq!(model.active_entry.path, PathBuf::from(root));
            assert!(matches!(
                model.selected_sidebar,
                SidebarSelection::Favorite(_)
            ));
        }
    }

    #[test]
    fn test_opening_a_volume_in_columns_starts_the_columns_afresh() {
        let mut model = host_view(PathType::Column);
        let _ = open_drive(
            drive("disk1", env!("CARGO_TARGET_TMPDIR"), "Data"),
            &mut model,
        );
        assert!(model
            .directory_columns
            .iter()
            .all(|c| c.path != *"/somewhere/else"));
    }
}
