use fyndyr::hosts::credentials::*;
use std::sync::Once;

static INIT: Once = Once::new();

#[test]
fn test_debug() {
    init_logger();
    let credentials = Credentials {
        username: "kenny".to_string(),
        password: Some("Password123".to_string()),
    };
    tracing::info!("Debug: {:?}", credentials);
    tracing::info!("Pretty: {:#?}", credentials);
    let result = true;
    assert!(result);
}

fn init_logger() {
    INIT.call_once(|| {
        tracing_subscriber::fmt()
            .with_test_writer()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .with_line_number(true)
            .without_time()
            .with_target(true)
            .with_ansi(true)
            .compact()
            .init();
    });
}

mod password_wiping {
    use fyndyr::app::model::*;
    use fyndyr::hosts::host::*;
    use fyndyr::hosts::login_dialog_state::*;
    use fyndyr::message_handlers::authentication::*;

    #[test]
    fn test_submitting_the_login_dialog_clears_the_password_field() {
        let mut model = Fyndyr {
            login_dialog_state: Some(LoginDialogState {
                host: Host {
                    name: "nas".into(),
                    ip: "192.0.2.1".into(),
                    ..Default::default()
                },
                username: "kenny".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        if let Some(dialog) = &mut model.login_dialog_state {
            dialog.set_password("hunter2".into());
        }

        let _ = connect_host(&mut model);

        let dialog = model
            .login_dialog_state
            .as_ref()
            .expect("still open while connecting");
        assert_eq!(dialog.password.as_str(), "");
    }

    #[test]
    fn test_taking_the_password_leaves_the_dialog_empty() {
        let mut dialog = LoginDialogState::default();
        dialog.set_password("hunter2".into());
        assert_eq!(dialog.take_password(), "hunter2");
        assert_eq!(dialog.password.as_str(), "");
    }

    #[test]
    fn test_secret_into_inner_keeps_the_text() {
        let secret = fyndyr::hosts::credentials::Secret("hunter2".into());
        assert_eq!(secret.into_inner(), "hunter2");
    }
}
