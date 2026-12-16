use crate::app::message::{DiskMessage, Message};
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::local::FileSystemLocal;
use crate::file_systems::remote::FileSystemRemote;
#[cfg(target_os = "linux")]
use crate::hosts::block_devices::{
    assign_kernel_devices, current_linux_blocks, unmounted_removable_drives,
};
use crate::hosts::connection::HostConnection;
use crate::hosts::disk_actions::{block_identity, proc_mounts, reconcile_drive, DiskAction};
use crate::hosts::drive::{same_device, Drive};
use crate::hosts::host::{is_local_ip, Host};
use crate::hosts::login_dialog_state::{LoginAttempt, LoginDialogState};
use crate::hosts::remote_session::RemoteSession;
use crate::hosts::ssh_connect::{run_command, ConnectError};
use crate::message_handlers::authentication::{
    focus_login_field, host_label, login_to_host, stop_refreshing,
};
use crate::message_handlers::listing::refresh_directory;
use crate::message_handlers::network::refresh_network;
use crate::services::background::on_thread;
use crate::services::persistence::sidebar::save_remote_hosts;
use crate::ui::confirm_dialog::state::ConfirmDialog;
use crate::ui::host::sidebar_item::HostSidebarItem;
use crate::ui::icons::REMOTE_HOST_ICON;
use crate::ui::sidebar::selection::SidebarSelection;
use crate::ui::toast::state::ToastKind;
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use sysinfo::Disks;
use uuid::Uuid;

/// Handles selecting a host in the sidebar or Refresh Host.
pub fn refresh_host(host: Host, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("refreshing host: {:?}", host);

    model.is_refreshing_host = true;
    model.selected_sidebar = SidebarSelection::Host;
    model.host_ip = host.ip.clone();
    model.clear_info_overlays();
    model.search.close();
    model.stop_folder_loads();

    // The answer names its host and request, so a late one can't overwrite newer drives
    let generation = model.drives_load.advance();
    let ip = host.ip.clone();
    let loaded = move |drives| Message::HostDrivesLoaded {
        generation,
        ip: ip.clone(),
        drives,
    };

    if host.is_local() {
        model.file_system = Arc::new(FileSystemLocal::new());
        return Task::perform(load_local_drives(), loaded);
    }

    match model.host_connections.get(&host.ip) {
        Some(connection @ HostConnection::Connected { session, .. }) => {
            model.file_system = Arc::new(FileSystemRemote::new(session.clone()));
            Task::perform(load_remote_drives(connection.clone()), loaded)
        }

        _ => login_to_host(host, model),
    }
}

async fn load_local_drives() -> Vec<Drive> {
    // sysinfo lists only mounted file systems, so unmounted removable volumes come from Linux block devices
    #[cfg(target_os = "linux")]
    {
        let mut drives = sysinfo_drives();
        let blocks = current_linux_blocks();
        // Fills in kernel nodes (/dev/sdb1), which Mount, First Aid and Erase need
        assign_kernel_devices(&mut drives, &blocks);
        let extra = unmounted_removable_drives(&blocks, &drives);
        if !extra.is_empty() {
            tracing::debug!(
                "unmounted removable volumes: {:?}",
                extra.iter().map(Drive::display_name).collect::<Vec<_>>()
            );
        }
        drives.extend(extra);
        drives
    }
    #[cfg(target_os = "macos")]
    {
        sysinfo_drives()
    }
}

/// Returns the mounted file systems, as sysinfo reports them.
fn sysinfo_drives() -> Vec<Drive> {
    let sys_disks = match Disks::new_with_refreshed_list() {
        Ok(disks) => disks,
        Err(error) => {
            tracing::warn!("Can't list mounted filesystems: {error}");
            return Vec::new();
        }
    };

    sys_disks
        .iter()
        .filter_map(|disk| {
            tracing::trace!(
                "sys_disk: {} {} {}",
                disk.name().display(),
                disk.file_system().display(),
                disk.mount_point().display()
            );

            let mount_point = disk.mount_point().to_string_lossy().into_owned();

            if mount_point.starts_with("/System/Volumes/") {
                return None;
            }

            let drive_type = if disk.is_removable() {
                "Removable".into()
            } else if mount_point == "/" {
                "Root".into()
            } else {
                "Physical".into()
            };

            let the_drive = Drive {
                name: disk.name().to_string_lossy().into_owned(),
                kind: disk.kind().to_string(),
                drive_type,
                is_removable: disk.is_removable(),
                file_system: disk.file_system().to_string_lossy().into_owned(),
                mount_point,
                total_space: disk.total_space(),
                available_space: disk.available_space(),
                unmounted: false,
                label: String::new(),
            };
            tracing::trace!("loading local drive: {:?}", the_drive);

            Some(the_drive)
        })
        .collect()
}

async fn load_remote_drives(connection: HostConnection) -> Vec<Drive> {
    on_thread(move || remote_drives(&connection))
        .await
        .unwrap_or_default()
}

/// Runs `df` on the host and parses its output.
fn remote_drives(connection: &HostConnection) -> Vec<Drive> {
    let host = connection.host();
    tracing::trace!(
        "loading remote drives for: '{}@{}:{}'",
        host.name,
        host.ip,
        host.port
    );

    let HostConnection::Connected { session, .. } = connection else {
        tracing::error!("load_remote_drives called without a connected session");
        return Vec::new();
    };

    // -k: 1024-byte blocks on both GNU (which ignores -P's 512) and BSD
    let df_cmd = "df -Pk";
    let output = {
        let ssh = match session.ssh.lock() {
            Ok(ssh) => ssh,
            Err(e) => {
                tracing::error!("Failed to lock SSH session: {:#?}", e);
                return Vec::new();
            }
        };
        run_command(&ssh, df_cmd)
    };
    let output = match output {
        Ok(out) => out,
        Err(e) => {
            tracing::error!("Error running ssh command {:?}: {:#?}", df_cmd, e);
            return Vec::new();
        }
    };

    tracing::trace!("parse_remote_df_output:");
    for (i, line) in output.lines().enumerate() {
        tracing::trace!("[{:02}] {}", i + 1, line);
    }

    parse_remote_df_output(&output, &session.home_dir)
}

pub fn select_drive(drive: Drive, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("selecting drive: {:?}", drive);

    if let Some(connection) = model.active_connection_mut() {
        connection.host_mut().active_drive = drive;
    }

    model.selected_sidebar = SidebarSelection::Host;

    Task::none()
}

/// Which way the arrow keys move the selection among the host's volumes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveStep {
    Previous,
    Next,
}

/// Returns the volume before or after `current`, staying put at either end; the first if `current` isn't listed.
pub fn neighbouring_drive<'a>(
    drives: &'a [Drive],
    current: &Drive,
    step: DriveStep,
) -> Option<&'a Drive> {
    let Some(index) = drives.iter().position(|drive| drive == current) else {
        return drives.first();
    };
    let index = match step {
        DriveStep::Previous => index.saturating_sub(1),
        DriveStep::Next => (index + 1).min(drives.len() - 1),
    };
    drives.get(index)
}

/// Returns whether the host view is shown with volumes and nothing over it.
pub fn host_view_has_drives(model: &Fyndyr) -> bool {
    matches!(
        model.selected_sidebar,
        SidebarSelection::Host | SidebarSelection::RemoteHost(..)
    ) && model.host_login_dialog().is_none()
        && model.context_menu_state.is_none()
        && model.info_overlay.is_none()
        && model
            .active_host()
            .is_some_and(|host| !host.drives.is_empty())
}

/// Arrow keys on the host view: selects the neighbouring volume.
pub fn step_drive(step: DriveStep, model: &mut Fyndyr) -> Task<Message> {
    let Some(host) = model.active_host() else {
        return Task::none();
    };
    match neighbouring_drive(&host.drives, &host.active_drive, step) {
        Some(drive) => Task::done(Message::SelectDrive {
            drive: drive.clone(),
        }),
        None => Task::none(),
    }
}

/// Opens the selected volume on the host view (Enter or Open).
pub fn open_selected_drive(model: &mut Fyndyr) -> Task<Message> {
    let Some(host) = model.active_host() else {
        return Task::none();
    };
    if !host.drives.contains(&host.active_drive) {
        return Task::none();
    }
    Task::done(Message::OpenDrive {
        drive: host.active_drive.clone(),
    })
}

pub fn open_drive(drive: Drive, model: &mut Fyndyr) -> Task<Message> {
    tracing::debug!("opening drive: {:?}", drive);
    // Opens the kernel's actual mount folder, which may differ from the host view's state after Erase
    let original = drive.clone();
    let drive = reconcile_drive(&drive, &proc_mounts());
    if drive != original {
        replace_listed_drive(model, &original, &drive, true);
    }

    if drive.unmounted {
        return Task::done(Message::Disk(DiskMessage::Run {
            action: DiskAction::Mount,
            drive,
        }));
    }
    model.drive_hover = None;

    model.expanded_entries.clear();
    model.selected_entries.clear();

    model.directory_columns.clear();
    model.active_entry = FileSystemEntry {
        path: PathBuf::from(&drive.mount_point),
        metadata: None,
    };

    if let Some(connection) = model.host_connections.get_mut(&model.host_ip) {
        connection.host_mut().active_drive = drive;
    }

    // Switches to file browsing in the current view mode
    model.selected_sidebar = SidebarSelection::Favorite(0);

    refresh_directory(model)
}

pub fn connection_result(
    host: Host,
    attempt: LoginAttempt,
    result: Result<RemoteSession, ConnectError>,
    model: &mut Fyndyr,
) -> Task<Message> {
    tracing::trace!(
        "connection_result host: '{}@{}:{}'",
        host.name,
        host.ip,
        host.port
    );
    if let Some(id) = attempt.notice {
        model.toasts.dismiss(id);
    }

    match result {
        Ok(session) => {
            let conn = HostConnection::Connected {
                host: host.clone(),
                session,
            };
            model.host_connections.insert(host.ip.clone(), conn);
            let username_changed = model.last_usernames.get(&host.ip) != Some(&attempt.username);
            model
                .last_usernames
                .insert(host.ip.clone(), attempt.username);
            model.login_dialog_state = None;
            let known = model.remote_hosts.iter().any(|h| h.ip == host.ip);
            let task = show_remote_host(host, model);
            // A known host is rewritten only if logged in as someone else
            if known && username_changed {
                save_remote_hosts(model);
            }
            task
        }

        Err(e) => {
            stop_refreshing(&host, model);
            model.host_connections.insert(
                host.ip.clone(),
                HostConnection::Disconnected { host: host.clone() },
            );
            if attempt.from_dialog {
                dialog_login_failed(host, e, model);
                Task::none()
            } else {
                key_login_failed(host, attempt.username, e, model)
            }
        }
    }
}

/// Shows in the login dialog why logging in from it failed.
fn dialog_login_failed(host: Host, e: ConnectError, model: &mut Fyndyr) {
    // Keeps what was typed: trusting a key reconnects with it
    let mut dialog = model
        .login_dialog_state
        .take()
        .filter(|dialog| dialog.host.ip == host.ip)
        .unwrap_or_else(|| LoginDialogState {
            host: host.clone(),
            ..Default::default()
        });
    match e {
        ConnectError::UnknownHostKey(key) => {
            dialog.error_message = None;
            model.confirm_dialog = Some(ConfirmDialog::trust_host_key(&host.name, key));
        }
        e => {
            tracing::error!("Couldn't connect to {}: {e}", host.ip);
            dialog.error_message = Some(e.to_string());

            dialog.keys_rejected = false;
        }
    }
    model.login_dialog_state = Some(dialog);
}

/// Handles failed key-only login: asks for a password only if one could help; host key and network errors aren't login problems.
fn key_login_failed(
    host: Host,
    username: String,
    e: ConnectError,
    model: &mut Fyndyr,
) -> Task<Message> {
    match e {
        ConnectError::UnknownHostKey(key) => {
            model.confirm_dialog = Some(ConfirmDialog::trust_host_key(&host.name, key));
            model.key_login_after_trust = Some(host);
        }
        ConnectError::AuthFailed(message) => {
            tracing::info!("No SSH key logged in to {} as {username}", host.ip);
            let dialog = LoginDialogState {
                host,
                username,
                error_message: Some(message),
                keys_rejected: true,
                ..Default::default()
            };
            let focus = focus_login_field(&dialog);
            model.login_dialog_state = Some(dialog);
            return focus;
        }
        e => {
            tracing::error!("Couldn't connect to {}: {e}", host.ip);
            model.toasts.push(
                ToastKind::Error,
                format!("Couldn\u{2019}t connect to {}", host_label(&host)),
                e.to_string(),
            );
        }
    }
    Task::none()
}

/// Opens a connected host: selects it in the sidebar (adding it the first time) and loads its drives.
pub fn show_remote_host(host: Host, model: &mut Fyndyr) -> Task<Message> {
    if let Some(item) = model.remote_hosts.iter().find(|h| h.ip == host.ip).cloned() {
        model.host_ip = host.ip.clone();
        model.selected_sidebar = SidebarSelection::RemoteHost(item.id);
        return refresh_host(model.sidebar_host(&item), model);
    }
    add_remote_host(
        HostSidebarItem {
            id: Uuid::new_v4(),
            label: host.name.clone(),
            icon_unicode: REMOTE_HOST_ICON,
            ip: host.ip,
        },
        model,
    )
}

/// Parses drives from `df -Pk` output; the /home mount opens at the user's home folder.
pub fn parse_remote_df_output(output: &str, home_dir: &Path) -> Vec<Drive> {
    output
        .lines()
        .skip(1) // Header
        .filter_map(|line| {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 6 {
                return None;
            }

            let source = parts[0];
            let blocks: u64 = parts[1].parse().unwrap_or(0);
            let available: u64 = parts[3].parse().unwrap_or(0);
            let mut mount_point = parts[5..].join(" "); // Mount points may contain spaces

            // Filter out system internal volumes to match local behavior
            if !source.starts_with("/dev/") {
                return None;
            }
            if mount_point.contains("/System/Volumes/") {
                return None;
            }

            let total_space = blocks * 1024;
            let available_space = available * 1024;

            // Hotplug mounts: Linux udisks (/run/media, /media) and macOS (/Volumes).
            // df has no removable flag, so the path is the signal.
            let is_removable = mount_point.starts_with("/Volumes")
                || mount_point.starts_with("/media/")
                || mount_point.starts_with("/run/media/");

            let drive_type = if mount_point == "/home" {
                mount_point = home_dir.to_string_lossy().into_owned();
                "Home".into()
            } else if mount_point == "/boot" {
                "Boot".into()
            } else if mount_point == "/" {
                "Root".into()
            } else if is_removable {
                "Removable".into()
            } else {
                tracing::warn!("weird mount_point: {:?}", mount_point);
                "Data".into()
            };

            let fstype = "ext4";

            let the_drive = Drive {
                name: source.replace("/dev/", ""),
                mount_point,
                file_system: fstype.to_string(),
                total_space,
                available_space,
                drive_type,
                is_removable,
                ..Default::default()
            };
            tracing::debug!("loading remote drive: {:?}", the_drive);

            Some(the_drive)
        })
        .collect()
}

pub fn host_drives_loaded(
    generation: u64,
    ip: String,
    mut drives: Vec<Drive>,
    model: &mut Fyndyr,
) -> Task<Message> {
    let drive_names: Vec<String> = drives.iter().map(|d| d.display_name()).collect();
    tracing::trace!("drives of {ip}: {:?}", drive_names);

    if !model.drives_load.is_current(generation) {
        tracing::debug!("ignoring outdated drives of {ip}");
        return Task::none();
    }
    if is_local_ip(&ip) {
        merge_unmounted_drives(&mut drives, &mut model.unmounted_drives);
        // A by-uuid row and an "unmounted" /dev/sda1 row are one stick.
        // Selecting the unmounted one is what made Mount, copy and Eject fail.
        prefer_mounted_twins(&mut drives);
    }
    if let Some(connection) = model.host_connections.get_mut(&ip) {
        let host = connection.host_mut();
        host.active_drive = reselected_drive(&drives, &host.active_drive);
        host.drives = drives;
    }
    model.is_refreshing_host = false;
    Task::none()
}

/// Volumes unmounted from the host view stay on it (until mounted again,
/// here or elsewhere), so Mount can bring them back. A volume the block
/// scan already listed (same device, with or without a `/dev/` prefix) is
/// not added a second time.
pub fn merge_unmounted_drives(drives: &mut Vec<Drive>, unmounted: &mut Vec<Drive>) {
    unmounted.retain(|gone| !drives.iter().any(|drive| same_device(drive, gone)));
    drives.extend(unmounted.iter().cloned());
}

/// The volume to select after reloading: the same one if it's still there
/// (same device and mount point, or the same device if only the mount point
/// changed). A mounted row wins over an unmounted twin of that device.
/// Otherwise the first volume.
pub fn reselected_drive(drives: &[Drive], previous: &Drive) -> Drive {
    drives
        .iter()
        .find(|drive| drive.name == previous.name && drive.mount_point == previous.mount_point)
        .or_else(|| {
            drives
                .iter()
                .filter(|drive| same_device(drive, previous))
                .min_by_key(|drive| u8::from(drive.unmounted))
        })
        .or_else(|| drives.first())
        .cloned()
        .unwrap_or_default()
}

/// Drop an unmounted row when the same device is already mounted. After
/// Erase the kernel node and a by-uuid mount can both be listed; the
/// unmounted one is the row whose Mount, copy and Eject do nothing useful.
pub fn prefer_mounted_twins(drives: &mut Vec<Drive>) {
    let mounted: Vec<String> = drives
        .iter()
        .filter(|drive| !drive.unmounted)
        .filter_map(block_identity)
        .collect();
    if mounted.is_empty() {
        return;
    }
    drives.retain(|drive| {
        if !drive.unmounted {
            return true;
        }
        match block_identity(drive) {
            Some(id) => !mounted.iter().any(|known| known == &id),
            None => true,
        }
    });
}

/// Replace every listed row of `previous` (and any twin of `updated`) with
/// `updated`, keeping its place. The selection follows when `select` is
/// set or the selected row was one of them.
pub fn replace_listed_drive(model: &mut Fyndyr, previous: &Drive, updated: &Drive, select: bool) {
    let Some(connection) = model.active_connection_mut() else {
        return;
    };
    let host = connection.host_mut();
    let follow = select
        || same_listed(&host.active_drive, previous)
        || same_listed(&host.active_drive, updated);
    let mut placed = false;
    let mut drives = Vec::with_capacity(host.drives.len());
    for drive in host.drives.drain(..) {
        if same_listed(&drive, previous) || same_listed(&drive, updated) {
            if !placed {
                drives.push(updated.clone());
                placed = true;
            }
        } else {
            drives.push(drive);
        }
    }
    if !placed {
        drives.push(updated.clone());
    }
    host.drives = drives;
    if follow {
        host.active_drive = updated.clone();
    }
}

fn same_listed(a: &Drive, b: &Drive) -> bool {
    same_device(a, b) || (!a.mount_point.is_empty() && a.mount_point == b.mount_point)
}

pub fn add_remote_host(item: HostSidebarItem, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("adding remote host {}", item.ip);

    if model.remote_hosts.iter().any(|h| h.ip == item.ip) {
        return Task::none();
    }

    let id = item.id;

    model.selected_sidebar = SidebarSelection::RemoteHost(id);
    model.remote_hosts.push(item.clone());
    model.host_ip = item.ip.clone();
    save_remote_hosts(model);

    refresh_host(model.sidebar_host(&item), model)
}

pub fn remove_remote_host(item: HostSidebarItem, model: &mut Fyndyr) -> Task<Message> {
    tracing::debug!("removing remote host {}", item.ip);

    // By address, like everywhere else: two hosts may share a name
    model.remote_hosts.retain(|h| h.ip != item.ip);
    model.context_menu_state = None;
    save_remote_hosts(model);

    // The host is gone for good: its login, its place in Back and Forward,
    // and its session (which closes when the last user of it lets go).
    // This machine's own address is shared with this machine, which stays.
    let local = is_local_ip(&item.ip);
    if !local {
        model.host_connections.remove(&item.ip);
        model.forward_history.forget_host(&item.ip);
    }
    model.last_usernames.remove(&item.ip);
    if model.login_dialog_state.as_ref().map(|d| &d.host.ip) == Some(&item.ip) {
        model.login_dialog_state = None;
    }
    if model.key_login_after_trust.as_ref().map(|h| &h.ip) == Some(&item.ip) {
        model.key_login_after_trust = None;
    }

    let showing = (!local && model.host_ip == item.ip)
        || model.selected_sidebar == SidebarSelection::RemoteHost(item.id);
    if !showing {
        return Task::none();
    }

    // Its drives or one of its folders is on screen (in any view): leave
    // for the Network view, as Finder does when what you are looking at
    // disappears, and let go of what was shown
    model.drives_load.advance();
    model.is_refreshing_host = false;
    model.file_system = Arc::new(FileSystemLocal::new());
    model.active_entry = FileSystemEntry::default();
    model.selected_entries.clear();
    model.anchor_entry = None;
    model.expanded_entries.clear();
    model.directory_columns.clear();
    model.preview_column = None;
    model.select_first_column = None;
    model.rename_state = None;
    model.drag_state = None;
    refresh_network(model)
}

pub fn host_entered(ip: String, model: &mut Fyndyr) -> Task<Message> {
    model.host_hover_ip = Some(ip);
    Task::none()
}

pub fn host_exit(model: &mut Fyndyr) -> Task<Message> {
    model.host_hover_ip = None;
    Task::none()
}
