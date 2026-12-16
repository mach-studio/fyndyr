use crate::hosts::credentials::Redacted;
use crate::hosts::host::Host;
use std::fmt::{self, Debug, Formatter};
use zeroize::Zeroizing;

/// The login dialog. Its `Debug` never shows the password.
#[derive(Clone)]
pub struct LoginDialogState {
    pub host: Host,
    pub username: String,
    // Wiped from memory when replaced or when the dialog closes
    pub password: Zeroizing<String>,
    pub error_message: Option<String>,
    // Shown because ssh-agent and key files failed, not because the user asked
    pub keys_rejected: bool,
}

impl Default for LoginDialogState {
    fn default() -> Self {
        Self {
            host: Host::default(),
            // Like ssh: the local user name, no password
            username: std::env::var("USER")
                .or_else(|_| std::env::var("USERNAME"))
                .unwrap_or_default(),
            password: Zeroizing::default(),
            error_message: None,
            keys_rejected: false,
        }
    }
}

impl LoginDialogState {
    /// Takes the typed password out of the dialog, leaving it empty.
    pub fn take_password(&mut self) -> String {
        std::mem::take(&mut *self.password)
    }

    /// Replaces the password with what was just typed; the old text is wiped.
    pub fn set_password(&mut self, password: String) {
        self.password = Zeroizing::new(password);
    }
}

impl Debug for LoginDialogState {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoginDialogState")
            .field("host", &self.host)
            .field("username", &self.username)
            .field("password", &Redacted(&self.password))
            .field("error_message", &self.error_message)
            .field("keys_rejected", &self.keys_rejected)
            .finish()
    }
}

pub const LOGIN_USERNAME_ID: &str = "login_username";
pub const LOGIN_PASSWORD_ID: &str = "login_password";

impl LoginDialogState {
    /// Returns the server's name in the dialog, or its address if it has no name.
    pub fn server_label(&self) -> &str {
        let name = self.host.name.trim();
        if name.is_empty() {
            self.host.ip.trim()
        } else {
            name
        }
    }

    /// Returns the sentence at the top of the dialog, like Finder's.
    pub fn prompt(&self) -> String {
        format!(
            "Enter your name and password for the server \u{201c}{}\u{201d}.",
            self.server_label()
        )
    }

    /// Returns whether Connect is allowed: needs a user name; the password is optional.
    pub fn can_connect(&self) -> bool {
        !self.username.trim().is_empty()
    }

    /// Returns the field to focus first: the password once there is a user name.
    pub fn first_field(&self) -> &'static str {
        if self.can_connect() {
            LOGIN_PASSWORD_ID
        } else {
            LOGIN_USERNAME_ID
        }
    }
}

/// Who a connection attempt logs in as, and how it was started.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoginAttempt {
    pub username: String,
    // Started from the login dialog; otherwise only ssh-agent and key files were tried
    pub from_dialog: bool,

    pub notice: Option<u64>,
}

/// Returns the user name to try keys with: the last one that logged in to the host, else the local one. `None` to ask.
pub fn key_login_username(last_used: Option<&str>, local: &str) -> Option<String> {
    [last_used.unwrap_or_default(), local]
        .into_iter()
        .map(str::trim)
        .find(|name| !name.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dialog(name: &str, ip: &str, username: &str) -> LoginDialogState {
        LoginDialogState {
            host: Host {
                name: name.into(),
                ip: ip.into(),
                port: 22,
                ..Default::default()
            },
            username: username.into(),
            ..Default::default()
        }
    }

    #[test]
    fn prompt_names_the_host() {
        assert_eq!(
            dialog("nas.local", "192.168.1.5", "kenny").prompt(),
            "Enter your name and password for the server \u{201c}nas.local\u{201d}."
        );
    }

    #[test]
    fn prompt_falls_back_to_the_address() {
        assert_eq!(
            dialog("  ", "192.168.1.5", "kenny").server_label(),
            "192.168.1.5"
        );
    }

    #[test]
    fn connect_needs_a_user_name() {
        assert!(dialog("nas", "10.0.0.2", "kenny").can_connect());
        assert!(!dialog("nas", "10.0.0.2", "").can_connect());
        assert!(!dialog("nas", "10.0.0.2", "   ").can_connect());
    }

    #[test]
    fn focus_starts_at_the_password_once_named() {
        assert_eq!(
            dialog("nas", "10.0.0.2", "kenny").first_field(),
            LOGIN_PASSWORD_ID
        );
        assert_eq!(
            dialog("nas", "10.0.0.2", "").first_field(),
            LOGIN_USERNAME_ID
        );
    }
}
