use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::file_systems::local::FileSystemLocal;
use fyndyr::file_systems::metadata::PathMetadata;
use fyndyr::file_systems::operations::{
    EntryType, FileSystem, FileSystemId, FileWriter, FsResult, PreviewRead,
};
use fyndyr::hosts::connection::HostConnection;
use fyndyr::hosts::host::Host;
use fyndyr::hosts::login_dialog_state::LoginDialogState;
use fyndyr::services::forward_history::Location;
use fyndyr::ui::host::sidebar_item::HostSidebarItem;
use fyndyr::ui::icons::REMOTE_HOST_ICON;
use fyndyr::ui::path::column::directory_column::DirectoryColumn;
use fyndyr::ui::path::path_type::PathType;
use fyndyr::ui::sidebar::selection::SidebarSelection;
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Once, Weak};
use uuid::Uuid;

const IP: &str = "192.0.2.7";
const OTHER_IP: &str = "192.0.2.8";

/// The local disk acting as a remote host's file system.
struct RemoteLike {
    local: FileSystemLocal,
}

impl FileSystem for RemoteLike {
    fn id(&self) -> FileSystemId {
        FileSystemId::Remote(Uuid::nil())
    }
    fn list_dir(&self, path: &Path) -> FsResult<Vec<FileSystemEntry>> {
        self.local.list_dir(path)
    }
    fn metadata(&self, path: &Path) -> FsResult<Option<PathMetadata>> {
        self.local.metadata(path)
    }
    fn entry_type(&self, path: &Path) -> FsResult<Option<EntryType>> {
        self.local.entry_type(path)
    }
    fn create_file(&self, path: &Path) -> FsResult<()> {
        self.local.create_file(path)
    }
    fn create_dir(&self, path: &Path) -> FsResult<()> {
        self.local.create_dir(path)
    }
    fn rename(&self, from: &Path, to: &Path) -> FsResult<()> {
        self.local.rename(from, to)
    }
    fn open_reader(&self, path: &Path) -> FsResult<Box<dyn Read + Send>> {
        self.local.open_reader(path)
    }
    fn create_writer(&self, path: &Path, mode: u32) -> FsResult<Box<dyn FileWriter>> {
        self.local.create_writer(path, mode)
    }
    fn read_link(&self, path: &Path) -> FsResult<PathBuf> {
        self.local.read_link(path)
    }
    fn create_symlink(&self, target: &Path, link: &Path) -> FsResult<()> {
        self.local.create_symlink(target, link)
    }
    fn remove_file(&self, path: &Path) -> FsResult<()> {
        self.local.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> FsResult<()> {
        self.local.remove_dir(path)
    }
    fn read_preview(&self, path: &Path, read: PreviewRead) -> FsResult<Vec<u8>> {
        self.local.read_preview(path, read)
    }
}

/// Returns a window model with its own in-memory database.
fn model() -> Fyndyr {
    static DATA_HOME: Once = Once::new();
    DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
    Fyndyr::default()
}

fn host(ip: &str) -> Host {
    Host {
        name: "arch-station".into(),
        ip: ip.into(),
        port: 22,
        ..Default::default()
    }
}

/// Returns a remote host in the sidebar, remembered from an earlier session.
fn restore(model: &mut Fyndyr, ip: &str) -> HostSidebarItem {
    let item = HostSidebarItem {
        id: Uuid::new_v4(),
        label: "arch-station".into(),
        icon_unicode: REMOTE_HOST_ICON,
        ip: ip.into(),
    };
    model.remote_hosts.push(item.clone());
    model.last_usernames.insert(ip.into(), "kenny".into());
    model
        .host_connections
        .insert(ip.into(), HostConnection::Disconnected { host: host(ip) });
    item
}

fn remove(model: &mut Fyndyr, item: &HostSidebarItem) {
    drop(update(
        model,
        Message::RemoveRemoteHost { item: item.clone() },
    ));
}

/// Returns whether the host's drives are showing.
fn show_host_view(model: &mut Fyndyr, item: &HostSidebarItem) {
    model.host_ip = item.ip.clone();
    model.selected_sidebar = SidebarSelection::Host;
    model.is_refreshing_host = true;
}

/// Opens a host folder with columns, a selection and an expanded row, as browsing leaves it.
/// Returns a weak reference to the stand-in file system, to see it released.
fn browse_host(model: &mut Fyndyr, item: &HostSidebarItem, view: PathType) -> Weak<RemoteLike> {
    let fs = Arc::new(RemoteLike {
        local: FileSystemLocal::new(),
    });
    let weak = Arc::downgrade(&fs);
    model.file_system = fs;
    model.host_ip = item.ip.clone();
    model.selected_sidebar = SidebarSelection::Favorite(0);
    model.path_type = view;
    let folder = PathBuf::from("/home/kenny/docs");
    let entry = FileSystemEntry::new(folder.join("notes.txt"), None);
    model.active_entry = FileSystemEntry::new(folder.clone(), None);
    model.selected_entries = HashSet::from([entry.clone()]);
    model.anchor_entry = Some(entry.clone());
    model.expanded_entries = HashSet::from([folder.clone()]);
    model.directory_columns = vec![DirectoryColumn {
        path: folder,
        entries: vec![entry.clone()],
        selected: Some(entry.path.clone()),
        ..Default::default()
    }];
    model.preview_column = Some(entry);
    weak
}

fn assert_on_network_view(model: &Fyndyr) {
    assert_eq!(model.selected_sidebar, SidebarSelection::Network);
    assert_eq!(model.host_ip, "127.0.0.1");
    assert_eq!(model.file_system.id(), FileSystemId::Local);
}

fn assert_nothing_of_the_host_is_left(model: &Fyndyr, ip: &str) {
    assert!(!model.remote_hosts.iter().any(|item| item.ip == ip));
    assert!(!model.host_connections.contains_key(ip));
    assert!(!model.last_usernames.contains_key(ip));
    assert!(!model.is_refreshing_host);
    assert!(model.selected_entries.is_empty());
    assert!(model.anchor_entry.is_none());
    assert!(model.expanded_entries.is_empty());
    assert!(model.directory_columns.is_empty());
    assert!(model.preview_column.is_none());
    assert!(model.rename_state.is_none());
    assert!(model.active_entry.path.as_os_str().is_empty());
}

#[test]
fn removing_the_host_whose_view_is_up_shows_the_network_view() {
    let mut model = model();
    let item = restore(&mut model, IP);
    show_host_view(&mut model, &item);

    remove(&mut model, &item);

    assert_on_network_view(&model);
    assert_nothing_of_the_host_is_left(&model, IP);
}

#[test]
fn removing_the_host_picked_in_the_sidebar_shows_the_network_view() {
    let mut model = model();
    let item = restore(&mut model, IP);
    model.selected_sidebar = SidebarSelection::RemoteHost(item.id);

    remove(&mut model, &item);

    assert_on_network_view(&model);
    assert_nothing_of_the_host_is_left(&model, IP);
}

#[test]
fn removing_a_host_whose_folder_is_open_leaves_every_view_for_the_network() {
    for view in [PathType::List, PathType::Icon, PathType::Column] {
        let mut model = model();
        let item = restore(&mut model, IP);
        let remote_fs = browse_host(&mut model, &item, view);

        remove(&mut model, &item);

        assert_on_network_view(&model);
        assert_nothing_of_the_host_is_left(&model, IP);
        assert_eq!(model.path_type, view, "the view mode is the user's choice");
        assert!(
            remote_fs.upgrade().is_none(),
            "{view:?}: the host's file system is still held"
        );
    }
}

#[test]
fn a_late_answer_about_the_removed_hosts_drives_is_ignored() {
    let mut model = model();
    let item = restore(&mut model, IP);
    show_host_view(&mut model, &item);
    let generation = model.drives_load.advance();

    remove(&mut model, &item);
    drop(update(
        &mut model,
        Message::HostDrivesLoaded {
            generation,
            ip: IP.into(),
            drives: Vec::new(),
        },
    ));

    assert!(!model.host_connections.contains_key(IP));
    assert_on_network_view(&model);
}

#[test]
fn removing_another_host_leaves_the_view_alone() {
    let mut model = model();
    let shown = restore(&mut model, IP);
    let other = restore(&mut model, OTHER_IP);
    show_host_view(&mut model, &shown);

    remove(&mut model, &other);

    assert_eq!(model.selected_sidebar, SidebarSelection::Host);
    assert_eq!(model.host_ip, IP);
    assert!(model.is_refreshing_host);
    assert!(model.host_connections.contains_key(IP));
    assert!(model.last_usernames.contains_key(IP));
    assert!(model.remote_hosts.iter().any(|item| item.ip == IP));
    assert_nothing_of_the_host_is_left_besides_the_list(&model, OTHER_IP);
}

fn assert_nothing_of_the_host_is_left_besides_the_list(model: &Fyndyr, ip: &str) {
    assert!(!model.remote_hosts.iter().any(|item| item.ip == ip));
    assert!(!model.host_connections.contains_key(ip));
    assert!(!model.last_usernames.contains_key(ip));
}

#[test]
fn removing_a_host_while_browsing_this_machine_keeps_the_folder_open() {
    let mut model = model();
    let item = restore(&mut model, IP);
    model.selected_sidebar = SidebarSelection::Favorite(0);
    model.active_entry = FileSystemEntry::new(PathBuf::from("/tmp"), None);
    model.selected_entries =
        HashSet::from([FileSystemEntry::new(PathBuf::from("/tmp/a.txt"), None)]);

    remove(&mut model, &item);

    assert_eq!(model.selected_sidebar, SidebarSelection::Favorite(0));
    assert_eq!(model.active_entry.path, PathBuf::from("/tmp"));
    assert_eq!(model.selected_entries.len(), 1);
    assert_nothing_of_the_host_is_left_besides_the_list(&model, IP);
}

#[test]
fn a_host_at_this_machines_own_address_does_not_take_this_machine_with_it() {
    // Removing a localhost SSH entry must not close the local folder or forget the local host
    let mut model = model();
    let local = model.host_ip.clone();
    let item = restore(&mut model, &local);
    model.host_connections.insert(
        local.clone(),
        HostConnection::Disconnected {
            host: Host::local(),
        },
    );
    model.selected_sidebar = SidebarSelection::Favorite(0);

    remove(&mut model, &item);

    assert_eq!(model.selected_sidebar, SidebarSelection::Favorite(0));
    assert!(model.host_connections.contains_key(&local));
    assert!(!model.remote_hosts.iter().any(|item| item.ip == local));
}

#[test]
fn the_removed_hosts_login_dialog_closes_but_another_hosts_stays() {
    let mut model = model();
    let item = restore(&mut model, IP);
    let other = restore(&mut model, OTHER_IP);
    model.login_dialog_state = Some(LoginDialogState {
        host: host(IP),
        ..Default::default()
    });
    model.key_login_after_trust = Some(host(IP));
    remove(&mut model, &item);
    assert!(model.login_dialog_state.is_none());
    assert!(model.key_login_after_trust.is_none());

    model.login_dialog_state = Some(LoginDialogState {
        host: host(OTHER_IP),
        ..Default::default()
    });
    model.key_login_after_trust = Some(host(OTHER_IP));
    remove(&mut model, &item);
    assert!(model.login_dialog_state.is_some());
    assert!(model.key_login_after_trust.is_some());
    remove(&mut model, &other);
    assert!(model.login_dialog_state.is_none());
}

fn network_view(model: &mut Fyndyr) {
    model.selected_sidebar = SidebarSelection::Network;
    model.host_ip = "127.0.0.1".into();
    model.file_system = Arc::new(FileSystemLocal::new());
}

fn this_machines_folder(model: &mut Fyndyr) {
    model.selected_sidebar = SidebarSelection::Favorite(0);
    model.host_ip = "127.0.0.1".into();
    model.file_system = Arc::new(FileSystemLocal::new());
    model.active_entry = FileSystemEntry::new(PathBuf::from("/tmp/a"), None);
}

#[test]
fn back_never_returns_to_a_removed_host() {
    let mut model = model();
    let item = restore(&mut model, IP);

    this_machines_folder(&mut model);
    let here = Location::of(&model);
    let remote_fs = browse_host(&mut model, &item, PathType::List);
    let there = Location::of(&model);
    model.forward_history.record(here, &there);
    network_view(&mut model);
    let network = Location::of(&model);
    model.forward_history.record(there, &network);
    assert!(model.forward_history.can_back());

    remove(&mut model, &item);
    assert!(
        remote_fs.upgrade().is_none(),
        "history keeps the host's file system"
    );

    drop(update(&mut model, Message::GoBack));
    assert_eq!(model.selected_sidebar, SidebarSelection::Favorite(0));
    assert_eq!(model.host_ip, "127.0.0.1");
    assert_eq!(model.active_entry.path, PathBuf::from("/tmp/a"));
    assert!(!model.forward_history.can_back());
}

#[test]
fn removing_the_host_on_screen_does_not_add_it_to_back() {
    let mut model = model();
    let item = restore(&mut model, IP);
    this_machines_folder(&mut model);
    let here = Location::of(&model);
    let remote_fs = browse_host(&mut model, &item, PathType::Column);
    let there = Location::of(&model);
    model.forward_history.record(here, &there);
    drop(there);

    remove(&mut model, &item);
    assert_on_network_view(&model);
    assert!(remote_fs.upgrade().is_none());

    assert!(model.forward_history.can_back());
    drop(update(&mut model, Message::GoBack));
    assert_eq!(model.selected_sidebar, SidebarSelection::Favorite(0));
    assert_eq!(model.host_ip, "127.0.0.1");
    assert!(!model.forward_history.can_back());

    assert!(model.forward_history.can_forward());
    drop(update(&mut model, Message::GoForward));
    assert_on_network_view(&model);
    assert!(!model.forward_history.can_forward());
}

#[test]
fn forward_never_returns_to_a_removed_host_either() {
    let mut model = model();
    let item = restore(&mut model, IP);
    this_machines_folder(&mut model);
    let here = Location::of(&model);
    browse_host(&mut model, &item, PathType::Icon);
    let there = Location::of(&model);
    model.forward_history.record(here, &there);

    drop(update(&mut model, Message::GoBack));
    assert!(model.forward_history.can_forward());

    remove(&mut model, &item);
    assert!(!model.forward_history.can_forward());
}
