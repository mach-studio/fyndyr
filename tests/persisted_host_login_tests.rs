use fyndyr::app::model::*;
use fyndyr::hosts::connection::*;
use fyndyr::hosts::host::*;
use fyndyr::hosts::login_dialog_state::*;
use fyndyr::hosts::ssh_connect::*;
use fyndyr::message_handlers::host::*;
use fyndyr::ui::host::sidebar_item::*;
use fyndyr::ui::icons::*;
use fyndyr::ui::sidebar::selection::*;
use fyndyr::ui::toast::state::*;
use std::sync::Once;
use uuid::Uuid;

const IP: &str = "192.0.2.7";

/// Returns a window model with its own in-memory database.
fn model() -> Fyndyr {
    static DATA_HOME: Once = Once::new();
    DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
    Fyndyr::default()
}

fn item(ip: &str) -> HostSidebarItem {
    HostSidebarItem {
        id: Uuid::new_v4(),
        label: "arch-station".into(),
        icon_unicode: REMOTE_HOST_ICON,
        ip: ip.into(),
    }
}

/// Adds a host as a restart leaves it: in the sidebar, disconnected, with the last user name.
fn restored(model: &mut Fyndyr, ip: &str) -> HostSidebarItem {
    let item = item(ip);
    model.remote_hosts.push(item.clone());
    model.last_usernames.insert(ip.into(), "kenny".into());
    model.host_connections.insert(
        ip.into(),
        HostConnection::Disconnected {
            host: Host {
                name: item.label.clone(),
                ip: ip.into(),
                port: 22,
                ..Default::default()
            },
        },
    );
    item
}

fn key_attempt() -> LoginAttempt {
    LoginAttempt {
        username: "kenny".into(),
        from_dialog: false,
        notice: None,
    }
}

fn refused() -> ConnectError {
    ConnectError::AuthFailed(
        "Couldn\u{2019}t log in as \u{201c}kenny\u{201d}: no SSH key was accepted".into(),
    )
}

#[test]
fn test_picking_a_restored_host_tries_keys_first() {
    let mut model = model();
    let item = restored(&mut model, IP);
    let _ = refresh_host(model.sidebar_host(&item), &mut model);

    assert!(model.is_refreshing_host);
    assert_eq!(model.selected_sidebar, SidebarSelection::Host);
    assert_eq!(model.host_ip, IP);
    assert!(matches!(
        model.host_connections.get(IP),
        Some(HostConnection::Connecting { .. })
    ));

    assert!(model.host_login_dialog().is_none());
}

#[test]
fn test_refused_keys_show_the_dialog_in_the_host_view_and_stop_refreshing() {
    let mut model = model();
    let item = restored(&mut model, IP);
    let host = model.sidebar_host(&item);
    let _ = refresh_host(host.clone(), &mut model);
    let _ = connection_result(host, key_attempt(), Err(refused()), &mut model);

    assert!(!model.is_refreshing_host, "Refreshing host… stuck on");
    let dialog = model
        .host_login_dialog()
        .expect("login dialog in the host view");
    assert_eq!(dialog.host.ip, IP);
    assert_eq!(dialog.username, "kenny");
    assert_eq!(dialog.password.as_str(), "");
    assert!(dialog.keys_rejected);
    assert_eq!(model.selected_sidebar, SidebarSelection::Host);
}

#[test]
fn test_a_network_error_stops_refreshing_without_the_dialog() {
    let mut model = model();
    let item = restored(&mut model, IP);
    let host = model.sidebar_host(&item);
    let _ = refresh_host(host.clone(), &mut model);
    let _ = connection_result(
        host,
        key_attempt(),
        Err(ConnectError::Failed("Couldn\u{2019}t connect".into())),
        &mut model,
    );

    assert!(!model.is_refreshing_host);
    assert!(model.host_login_dialog().is_none());
    assert!(model
        .toasts
        .items()
        .iter()
        .any(|toast| toast.kind == ToastKind::Error));
}

#[test]
fn test_another_hosts_failed_login_leaves_the_shown_host_alone() {
    let mut model = model();
    let first = restored(&mut model, IP);
    let second = restored(&mut model, "192.0.2.8");
    let first_host = model.sidebar_host(&first);
    let _ = refresh_host(first_host.clone(), &mut model);

    let _ = refresh_host(model.sidebar_host(&second), &mut model);
    let _ = connection_result(first_host, key_attempt(), Err(refused()), &mut model);

    assert!(
        model.is_refreshing_host,
        "the second host is still logging in"
    );

    assert!(model.host_login_dialog().is_none());
}
