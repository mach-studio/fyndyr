use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::hosts::connection::HostConnection;
use crate::hosts::credentials::Credentials;
use crate::hosts::host::Host;
use crate::hosts::login_dialog_state::{key_login_username, LoginAttempt, LoginDialogState};
use crate::hosts::ssh_connect::{connect, ConnectError, ConnectOptions};
use crate::message_handlers::host::show_remote_host;
use crate::services::background::on_thread;
use crate::ui::toast::state::ToastKind;
use iced::widget::operation;
use iced::Task;

/// Logs in with what was typed in the login dialog.
pub fn connect_host(model: &mut Fyndyr) -> Task<Message> {
    let dialog = match &mut model.login_dialog_state {
        Some(d) if d.can_connect() => d,
        _ => return Task::none(),
    };

    // Moves the password into the attempt and clears the field, so no copy stays in the dialog
    let host = dialog.host.clone();
    let credentials = Credentials {
        username: dialog.username.trim().to_string(),
        password: Some(dialog.take_password()),
    };
    model.key_login_after_trust = None;
    start_connect(host, credentials, true, model)
}

/// Handles picking a remote host: tries ssh-agent and key files, and shows the login dialog only if that fails.
pub fn login_to_host(host: Host, model: &mut Fyndyr) -> Task<Message> {
    match model.host_connections.get(&host.ip) {
        Some(HostConnection::Connecting { .. }) => return Task::none(),
        Some(HostConnection::Connected { host, .. }) => {
            let host = host.clone();
            return show_remote_host(host, model);
        }
        _ => {}
    }
    let local = LoginDialogState::default().username;
    let last_used = model.last_usernames.get(&host.ip).map(String::as_str);
    let Some(username) = key_login_username(last_used, &local) else {
        stop_refreshing(&host, model);
        return open_login_dialog(host, model);
    };
    model.login_dialog_state = None;
    let credentials = Credentials {
        username,
        password: None,
    };
    start_connect(host, credentials, false, model)
}

/// Connects off the UI thread; the result comes back as `ConnectionResult`.
fn start_connect(
    host: Host,
    credentials: Credentials,
    from_dialog: bool,
    model: &mut Fyndyr,
) -> Task<Message> {
    model.host_connections.insert(
        host.ip.clone(),
        HostConnection::Connecting { host: host.clone() },
    );

    let notice = (!from_dialog).then(|| {
        model.toasts.push(
            ToastKind::Info,
            format!("Connecting to {}\u{2026}", host_label(&host)),
            format!(
                "Logging in as \u{201c}{}\u{201d} with your SSH keys",
                credentials.username
            ),
        )
    });
    let attempt = LoginAttempt {
        username: credentials.username.clone(),
        from_dialog,
        notice,
    };

    let options = ConnectOptions::for_user();
    let ip = host.ip.clone();
    let port = host.port;
    Task::perform(
        on_thread(move || connect(&ip, port, &credentials, &options)),
        move |result| Message::ConnectionResult {
            host,
            attempt,
            result: result.unwrap_or_else(|| {
                Err(ConnectError::Failed(
                    "The connection stopped unexpectedly".into(),
                ))
            }),
        },
    )
}

/// Stops "Refreshing host…" when a login to the shown host ends without its drives.
pub fn stop_refreshing(host: &Host, model: &mut Fyndyr) {
    if host.ip == model.host_ip {
        model.is_refreshing_host = false;
    }
}

/// Returns the host's name, or its address if it has none.
pub fn host_label(host: &Host) -> &str {
    if host.name.is_empty() {
        &host.ip
    } else {
        &host.name
    }
}

/// Shows the login dialog for a network device.
pub fn open_login_dialog(host: Host, model: &mut Fyndyr) -> Task<Message> {
    let dialog = LoginDialogState {
        username: model
            .last_usernames
            .get(&host.ip)
            .cloned()
            .unwrap_or_else(|| LoginDialogState::default().username),
        host,
        ..Default::default()
    };
    let focus = focus_login_field(&dialog);
    model.login_dialog_state = Some(dialog);
    focus
}

/// Focuses the field to type in first.
pub fn focus_login_field(dialog: &LoginDialogState) -> Task<Message> {
    operation::focus(dialog.first_field())
}

pub fn update_login_username(username: String, model: &mut Fyndyr) -> Task<Message> {
    if let Some(dialog) = &mut model.login_dialog_state {
        dialog.username = username;
    }
    Task::none()
}

pub fn update_login_password(password: String, model: &mut Fyndyr) -> Task<Message> {
    if let Some(dialog) = &mut model.login_dialog_state {
        dialog.set_password(password);
    }
    Task::none()
}

/// Closes the login dialog.
pub fn close_login_dialog(model: &mut Fyndyr) -> Task<Message> {
    model.login_dialog_state = None;
    Task::none()
}
