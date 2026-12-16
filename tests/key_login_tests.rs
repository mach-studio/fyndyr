use fyndyr::app::model::*;
use fyndyr::hosts::connection::*;
use fyndyr::hosts::host::*;
use fyndyr::hosts::known_hosts::*;
use fyndyr::hosts::login_dialog_state::*;
use fyndyr::hosts::ssh_connect::*;
use fyndyr::message_handlers::authentication::*;
use fyndyr::message_handlers::host::*;
use fyndyr::message_handlers::notices::*;
use fyndyr::ui::confirm_dialog::state::*;
use fyndyr::ui::toast::state::*;
use std::sync::Once;

const KEY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIPdZ4VDiuVqJwpA6kvUDspONwIjXKg6v79kqAabLkFKC";

/// Returns a window model with its own in-memory database.
fn model() -> Fyndyr {
    static DATA_HOME: Once = Once::new();
    DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
    Fyndyr::default()
}

/// Nothing listens on port 1, so a real attempt fails at once.
fn nas() -> Host {
    Host {
        name: "nas".into(),
        ip: "127.0.0.1".into(),
        port: 1,
        ..Default::default()
    }
}

fn unverified() -> UnverifiedHostKey {
    UnverifiedHostKey {
        name: "[127.0.0.1]:1".into(),
        key: HostKey::from_blob(&base64_decode(KEY).unwrap()).unwrap(),
        known_types: Vec::new(),
    }
}

/// Checks what `login_to_host` starts with: keys only, a "Connecting…" toast.
fn key_attempt(model: &mut Fyndyr) -> LoginAttempt {
    let notice = model.toasts.push(ToastKind::Info, "Connecting to nas…", "");
    LoginAttempt {
        username: "kenny".into(),
        from_dialog: false,
        notice: Some(notice),
    }
}

fn is_connecting(model: &Fyndyr) -> bool {
    matches!(
        model.host_connections.get("127.0.0.1"),
        Some(HostConnection::Connecting { .. })
    )
}

#[test]
fn test_the_last_user_name_wins_then_the_local_one() {
    assert_eq!(
        key_login_username(Some("admin"), "kenny").as_deref(),
        Some("admin")
    );
    assert_eq!(key_login_username(None, "kenny").as_deref(), Some("kenny"));
    assert_eq!(
        key_login_username(Some("  "), "kenny").as_deref(),
        Some("kenny")
    );

    assert_eq!(key_login_username(None, ""), None);
    assert_eq!(key_login_username(Some(""), " "), None);
}

#[test]
fn test_picking_a_host_tries_keys_without_the_dialog() {
    let mut model = model();
    model
        .last_usernames
        .insert("127.0.0.1".into(), "admin".into());
    let _ = login_to_host(nas(), &mut model);

    assert!(model.login_dialog_state.is_none());
    assert!(is_connecting(&model));
    let toast = &model.toasts.items()[0];
    assert_eq!(toast.kind, ToastKind::Info);
    assert_eq!(toast.title, "Connecting to nas\u{2026}");
    assert!(
        toast.body.contains("\u{201c}admin\u{201d}"),
        "{}",
        toast.body
    );
}

#[test]
fn test_picking_a_host_again_while_it_connects_does_nothing() {
    let mut model = model();
    model.host_connections.insert(
        "127.0.0.1".into(),
        HostConnection::Connecting { host: nas() },
    );
    let _ = login_to_host(nas(), &mut model);
    assert!(model.login_dialog_state.is_none());
    assert!(model.toasts.items().is_empty());
}

#[test]
fn test_the_dialog_starts_with_the_last_user_name() {
    let mut model = model();
    model
        .last_usernames
        .insert("127.0.0.1".into(), "admin".into());
    let _ = open_login_dialog(nas(), &mut model);
    let dialog = model.login_dialog_state.unwrap();
    assert_eq!(dialog.username, "admin");
    assert_eq!(dialog.password.as_str(), "");
}

#[test]
fn test_refused_keys_open_the_dialog_with_the_user_name_tried() {
    let mut model = model();
    let attempt = key_attempt(&mut model);
    let message = "Couldn\u{2019}t log in as \u{201c}kenny\u{201d}: no SSH key was accepted";
    let _ = connection_result(
        nas(),
        attempt,
        Err(ConnectError::AuthFailed(message.into())),
        &mut model,
    );

    let dialog = model.login_dialog_state.as_ref().unwrap();
    assert_eq!(dialog.host, nas());
    assert_eq!(dialog.username, "kenny");
    assert_eq!(dialog.password.as_str(), "");
    assert_eq!(dialog.error_message.as_deref(), Some(message));

    assert!(dialog.keys_rejected);

    assert!(model.toasts.items().is_empty());
    assert!(matches!(
        model.host_connections.get("127.0.0.1"),
        Some(HostConnection::Disconnected { .. })
    ));
}

#[test]
fn test_an_unknown_host_key_asks_to_trust_it_not_to_log_in() {
    let mut model = model();
    let attempt = key_attempt(&mut model);
    let _ = connection_result(
        nas(),
        attempt,
        Err(ConnectError::UnknownHostKey(unverified())),
        &mut model,
    );

    assert!(model.login_dialog_state.is_none());
    match &model.confirm_dialog {
        Some(ConfirmDialog {
            action: ConfirmAction::TrustHostKey(host),
            ..
        }) => assert_eq!(host, &unverified()),
        other => panic!("{other:?}"),
    }
    assert_eq!(model.key_login_after_trust, Some(nas()));

    let _ = confirm_dialog_cancelled(&mut model);
    assert!(model.key_login_after_trust.is_none());
    assert!(model.login_dialog_state.is_none());
}

#[test]
fn test_host_key_and_network_problems_are_told_not_asked() {
    for error in [
        ConnectError::HostKeyChanged(unverified()),
        ConnectError::HostKeyRevoked(unverified()),
        ConnectError::Failed("Couldn\u{2019}t connect to 127.0.0.1:1".into()),
    ] {
        let mut model = model();
        let attempt = key_attempt(&mut model);
        let expected = error.to_string();
        let _ = connection_result(nas(), attempt, Err(error), &mut model);

        assert!(model.login_dialog_state.is_none());
        assert!(model.confirm_dialog.is_none());
        let [toast] = model.toasts.items() else {
            panic!("{:?}", model.toasts.items());
        };
        assert_eq!(toast.kind, ToastKind::Error);
        assert_eq!(toast.title, "Couldn\u{2019}t connect to nas");
        assert_eq!(toast.body, expected);
    }
}

#[test]
fn test_dialog_logins_still_report_in_the_dialog() {
    let mut model = model();
    let _ = open_login_dialog(nas(), &mut model);
    if let Some(dialog) = &mut model.login_dialog_state {
        dialog.username = "kenny".into();
        dialog.set_password("wrong".into());
    }
    let attempt = LoginAttempt {
        username: "kenny".into(),
        from_dialog: true,
        notice: None,
    };
    let _ = connection_result(
        nas(),
        attempt,
        Err(ConnectError::AuthFailed("the password was refused".into())),
        &mut model,
    );
    let dialog = model.login_dialog_state.unwrap();
    assert_eq!(dialog.password.as_str(), "wrong");
    assert_eq!(
        dialog.error_message.as_deref(),
        Some("the password was refused")
    );
    assert!(model.toasts.items().is_empty());
}

#[test]
fn test_a_dialog_login_drops_a_waiting_key_login() {
    let mut model = model();
    model.key_login_after_trust = Some(nas());
    let _ = open_login_dialog(nas(), &mut model);
    let _ = connect_host(&mut model);
    assert!(model.key_login_after_trust.is_none());
    assert!(is_connecting(&model));
}

#[test]
fn test_connect_without_a_user_name_does_nothing() {
    let mut model = model();
    let _ = open_login_dialog(nas(), &mut model);
    if let Some(dialog) = &mut model.login_dialog_state {
        dialog.username = "  ".into();
    }
    let _ = connect_host(&mut model);
    assert!(!is_connecting(&model));
    assert!(model.login_dialog_state.is_some());
}

#[test]
fn test_opening_the_dialog_by_hand_isnt_about_keys() {
    let mut model = model();
    let _ = open_login_dialog(nas(), &mut model);
    assert!(!model.login_dialog_state.unwrap().keys_rejected);
}

#[test]
fn test_a_failed_password_replaces_the_keys_note_with_the_error() {
    let mut model = model();
    let attempt = key_attempt(&mut model);
    let _ = connection_result(
        nas(),
        attempt,
        Err(ConnectError::AuthFailed("no SSH key was accepted".into())),
        &mut model,
    );
    let attempt = LoginAttempt {
        username: "kenny".into(),
        from_dialog: true,
        notice: None,
    };
    let _ = connection_result(
        nas(),
        attempt,
        Err(ConnectError::AuthFailed("wrong password".into())),
        &mut model,
    );
    let dialog = model.login_dialog_state.unwrap();
    assert!(!dialog.keys_rejected);
    assert_eq!(dialog.error_message.as_deref(), Some("wrong password"));
}
