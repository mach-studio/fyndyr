mod common;
use common::FaultyFs;
use fyndyr::app::model::Fyndyr;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::hosts::{connection::HostConnection, drive::Drive, host::Host};
use fyndyr::message_handlers::listing::{column_listed, folder_listed, refresh_directory};
use fyndyr::services::persistence::database::schema::Schema;
use fyndyr::ui::icons::FolderKind;
use fyndyr::ui::navigation::title::{folder_display_name, title_for, window_title, TitleIcon};
use fyndyr::ui::path::column::directory_column::DirectoryColumn;
use fyndyr::ui::path::path_type::PathType;
use fyndyr::ui::sidebar::selection::SidebarSelection;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

fn model() -> Fyndyr {
    Fyndyr {
        schema: Schema::in_memory().unwrap(),
        ..Default::default()
    }
}

#[test]
fn network_and_trash_have_their_own_names_and_icons() {
    let mut model = model();
    model.selected_sidebar = SidebarSelection::Network;
    assert_eq!(title_for(&model).description, "Network");
    assert_eq!(title_for(&model).icon, TitleIcon::Network);
    model.selected_sidebar = SidebarSelection::Trash;
    for empty in [false, true] {
        model.trash_is_empty = empty;
        assert_eq!(title_for(&model).description, "Trash");
        assert_eq!(title_for(&model).icon, TitleIcon::Trash { empty });
    }
}

#[test]
fn host_title_uses_the_active_host_and_its_drive_information() {
    let mut model = model();
    let mut host = Host {
        name: "arch-station".into(),
        ip: "192.0.2.1".into(),
        ..Default::default()
    };
    host.name = "mac-studio".into();
    host.drives = vec![Drive {
        file_system: "apfs".into(),
        mount_point: "/".into(),
        ..Default::default()
    }];
    model.host_ip = host.ip.clone();
    model
        .host_connections
        .insert(host.ip.clone(), HostConnection::Disconnected { host });
    model.selected_sidebar = SidebarSelection::Host;
    assert_eq!(title_for(&model).description, "mac-studio");
}

#[test]
fn a_successful_listing_selects_empty_or_full_even_when_hidden_files_are_filtered() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let mut model = model();
    model.path_type = PathType::List;
    model.active_entry = FileSystemEntry::new(path.clone(), None);
    let generation = model.folder_load.advance();
    let _ = folder_listed(generation, path.clone(), Ok(Vec::new()), &mut model);
    assert_eq!(title_for(&model).description, folder_display_name(&path));
    assert_eq!(
        title_for(&model).tooltip,
        path.to_string_lossy().into_owned()
    );
    assert_eq!(window_title(&model), folder_display_name(&path));
    assert_eq!(
        title_for(&model).icon,
        TitleIcon::Folder {
            kind: FolderKind::PlainFolder,
            empty: true
        }
    );

    let hidden = path.join(".hidden");
    fs::write(&hidden, "x").unwrap();
    let entry = FileSystemEntry::from_local(hidden.clone(), fs::symlink_metadata(hidden).unwrap());
    model.settings.show_hidden_files = false;
    let generation = model.folder_load.advance();
    let _ = folder_listed(generation, path.clone(), Ok(vec![entry]), &mut model);
    assert_eq!(
        title_for(&model).icon,
        TitleIcon::Folder {
            kind: FolderKind::PlainFolder,
            empty: false
        }
    );
    assert!(!model.folder_is_known_empty(&path));
}

#[test]
fn columns_show_the_deepest_folder_path_and_its_known_folder_type() {
    let mut model = model();
    let root = PathBuf::from("/example");
    let downloads = root.join("Downloads");
    model.active_entry = FileSystemEntry::new(root.clone(), None);
    model.path_type = PathType::Column;
    model.directory_columns = vec![
        DirectoryColumn {
            path: root,
            ..Default::default()
        },
        DirectoryColumn {
            path: downloads.clone(),
            ..Default::default()
        },
    ];
    // An unopened or pending column isn't assumed to be empty
    assert_eq!(
        title_for(&model).icon,
        TitleIcon::Folder {
            kind: FolderKind::Downloads,
            empty: false
        }
    );
    let generation = model.column_load.advance();
    let _ = column_listed(generation, downloads.clone(), Ok(Vec::new()), &mut model);
    assert_eq!(title_for(&model).description, "Downloads");
    assert_eq!(
        title_for(&model).tooltip,
        downloads.to_string_lossy().into_owned()
    );
    assert_eq!(
        title_for(&model).icon,
        TitleIcon::Folder {
            kind: FolderKind::Downloads,
            empty: true
        }
    );
}

#[test]
fn empty_state_is_isolated_by_filesystem_and_invalidated_by_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let mut model = model();
    model.active_entry = FileSystemEntry::new(path.clone(), None);
    model.remember_folder_contents(&path, &[]);
    assert!(model.folder_is_known_empty(&path));
    let _ = refresh_directory(&mut model);
    assert!(!model.folder_is_known_empty(&path));
    model.remember_folder_contents(&path, &[]);
    model.file_system = Arc::new(FaultyFs::remote());
    assert!(!model.folder_is_known_empty(&path));
}
