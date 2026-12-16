use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::metadata::PathMetadata;
use crate::hosts::connection::HostConnection;
use crate::hosts::host::{is_local_ip, Host};
use crate::services::persistence::database::favorite::Favorite;
use crate::services::persistence::database::host::Host as StoredHost;
use crate::ui::favorite::sidebar_item::FavoriteSidebarItem;
use crate::ui::host::sidebar_item::HostSidebarItem;
use crate::ui::icons::{
    DESKTOP_ICON, DOCUMENTS_ICON, DOWNLOADS_ICON, ENTRY_FAVORITE_ICON, HOME_ICON, MOVIES_ICON,
    MUSIC_ICON, PICTURES_ICON, PROJECTS_ICON, REMOTE_HOST_ICON,
};
use crate::ui::toast::state::ToastKind;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Set once the first-run favorites have been added, so removing them all doesn't bring them back.
const FAVORITES_SEEDED: &str = "favorites_seeded";

/// The favorites a first run starts with: Home and its usual folders.
pub fn default_favorites(home_dir: &Path) -> Vec<FavoriteSidebarItem> {
    [
        ("Home", PathBuf::from(home_dir)),
        ("Documents", home_dir.join("Documents")),
        ("Downloads", home_dir.join("Downloads")),
        ("Movies", home_dir.join("Movies")),
        ("Music", home_dir.join("Music")),
        ("Pictures", home_dir.join("Pictures")),
    ]
    .into_iter()
    .map(|(label, path)| favorite_item(label, path, home_dir))
    .collect()
}

/// Returns a favorite's icon: Home and its usual folders have their own, others use the favorite folder icon.
pub fn favorite_icon(path: &Path, home_dir: &Path) -> char {
    if path == home_dir {
        return HOME_ICON;
    }
    if path.parent() == Some(home_dir) {
        match path.file_name().and_then(|n| n.to_str()) {
            Some("Desktop") => return DESKTOP_ICON,
            Some("Documents") => return DOCUMENTS_ICON,
            Some("Downloads") => return DOWNLOADS_ICON,
            Some("Movies") => return MOVIES_ICON,
            Some("Music") => return MUSIC_ICON,
            Some("Pictures") => return PICTURES_ICON,
            Some("Projects") => return PROJECTS_ICON,
            _ => {}
        }
    }
    ENTRY_FAVORITE_ICON
}

fn favorite_item(label: &str, path: PathBuf, home_dir: &Path) -> FavoriteSidebarItem {
    // A missing folder stays a favorite; it may be on an unmounted drive
    let metadata = path
        .metadata()
        .ok()
        .map(|metadata| PathMetadata::from_local(metadata, &path));
    FavoriteSidebarItem {
        label: label.to_string(),
        icon_unicode: favorite_icon(&path, home_dir),
        entry: FileSystemEntry::new(path, metadata),
    }
}

/// Loads the sidebar from fyndyr.db: the favorites (first-run ones if never added) and remote hosts with their last user names.
/// Hosts start disconnected and log in again when clicked.
pub fn load_sidebar(home_dir: &Path, model: &mut Fyndyr) {
    load_favorites(home_dir, model);
    load_remote_hosts(model);
}

fn load_favorites(home_dir: &Path, model: &mut Fyndyr) {
    let stored = match model.schema.get_favorites() {
        Ok(stored) => stored,
        Err(e) => {
            tracing::error!("Couldn't read favorites from fyndyr.db: {e}");
            model.favorites = default_favorites(home_dir);
            return;
        }
    };
    let seeded = matches!(model.schema.get_meta(FAVORITES_SEEDED), Ok(Some(_)));

    if stored.is_empty() && !seeded {
        model.favorites = default_favorites(home_dir);
        save_favorites(model);
    } else {
        model.favorites = stored
            .iter()
            .map(|f| favorite_item(&f.name, PathBuf::from(&f.path), home_dir))
            .collect();
    }
    if !seeded {
        if let Err(e) = model.schema.set_meta(FAVORITES_SEEDED, "1") {
            tracing::error!("Couldn't write to fyndyr.db: {e}");
        }
    }
}

fn load_remote_hosts(model: &mut Fyndyr) {
    let stored = match model.schema.get_hosts() {
        Ok(stored) => stored,
        Err(e) => {
            tracing::error!("Couldn't read remote hosts from fyndyr.db: {e}");
            return;
        }
    };
    for host in stored {
        if host.ip.is_empty()
            || is_local_ip(&host.ip)
            || model.remote_hosts.iter().any(|h| h.ip == host.ip)
        {
            continue;
        }
        model.remote_hosts.push(HostSidebarItem {
            id: Uuid::new_v4(),
            label: host.name.clone(),
            icon_unicode: REMOTE_HOST_ICON,
            ip: host.ip.clone(),
        });
        if let Some(username) = host.last_username.filter(|u| !u.is_empty()) {
            model.last_usernames.insert(host.ip.clone(), username);
        }
        model
            .host_connections
            .entry(host.ip.clone())
            .or_insert_with(|| HostConnection::Disconnected {
                host: Host {
                    name: host.name,
                    ip: host.ip,
                    port: host.port,
                    ..Default::default()
                },
            });
    }
}

/// Saves the favorites as the sidebar shows them.
pub fn save_favorites(model: &mut Fyndyr) {
    let favorites: Vec<Favorite> = model
        .favorites
        .iter()
        .map(|item| Favorite {
            name: item.label.clone(),
            path: item.entry.path.to_string_lossy().into_owned(),
            ..Default::default()
        })
        .collect();
    if let Err(e) = model.schema.save_favorites(&favorites) {
        tracing::error!("Couldn't save favorites to fyndyr.db: {e}");
        model.toasts.push(
            ToastKind::Error,
            "Couldn\u{2019}t save favorites",
            e.to_string(),
        );
    }
}

/// Saves the remote hosts as the sidebar shows them, with port and last user name (never a password).
pub fn save_remote_hosts(model: &mut Fyndyr) {
    let hosts: Vec<StoredHost> = model
        .remote_hosts
        .iter()
        .map(|item| {
            let host = model.sidebar_host(item);
            StoredHost {
                name: item.label.clone(),
                ip: item.ip.clone(),
                port: if host.port == 0 { 22 } else { host.port },
                last_username: model.last_usernames.get(&item.ip).cloned(),
                ..Default::default()
            }
        })
        .collect();
    if let Err(e) = model.schema.save_hosts(&hosts) {
        tracing::error!("Couldn't save remote hosts to fyndyr.db: {e}");
        model.toasts.push(
            ToastKind::Error,
            "Couldn\u{2019}t save remote hosts",
            e.to_string(),
        );
    }
}
