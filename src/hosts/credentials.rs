use std::fmt::{self, Debug, Formatter};
use zeroize::Zeroize;

/// A user login.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct Credentials {
    pub username: String,
    pub password: Option<String>,
}

impl Drop for Credentials {
    fn drop(&mut self) {
        if let Some(password) = &mut self.password {
            password.zeroize();
        }
    }
}

impl Debug for Credentials {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credentials")
            .field("username", &self.username)
            .field("password", &self.password.as_deref().map(Redacted))
            .finish()
    }
}

/// Text that must never be logged (a password as typed): `Debug` shows only whether it is empty. Wiped when dropped.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct Secret(pub String);

impl Secret {
    pub fn into_inner(mut self) -> String {
        std::mem::take(&mut self.0)
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl Debug for Secret {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Redacted(&self.0).fmt(f)
    }
}

/// Returns a stand-in for a secret in `Debug` output: `""` if empty, `<redacted>` otherwise.
#[derive(Clone, Copy)]
pub struct Redacted<'a>(pub &'a str);

impl Debug for Redacted<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            f.write_str("\"\"")
        } else {
            f.write_str("<redacted>")
        }
    }
}
