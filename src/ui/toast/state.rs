use crate::file_systems::operations::{FsError, FsErrorKind};

/// Maximum number of toasts shown; older ones make way for new ones.
pub const MAX_TOASTS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Error,
    Info,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub id: u64,
    pub kind: ToastKind,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Default)]
pub struct Toasts {
    items: Vec<Toast>,
    next_id: u64,
}

impl Toasts {
    /// Returns the toasts, newest last.
    pub fn items(&self) -> &[Toast] {
        &self.items
    }

    pub fn push(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        body: impl Into<String>,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(Toast {
            id,
            kind,
            title: title.into(),
            body: body.into(),
        });
        if self.items.len() > MAX_TOASTS {
            self.items.remove(0);
        }
        id
    }

    /// Logs the errors and shows them, unless there are none.
    pub fn errors(&mut self, title: &str, errors: &[FsError]) -> Option<u64> {
        for error in errors {
            tracing::error!("{title}: {error} ({:?})", error.kind);
        }
        if errors.is_empty() {
            return None;
        }
        Some(self.push(ToastKind::Error, title, describe_errors(errors)))
    }

    /// Logs the error and shows it.
    pub fn error(&mut self, title: &str, error: &FsError) -> u64 {
        tracing::error!("{title}: {error} ({:?})", error.kind);
        self.push(ToastKind::Error, title, describe_error(error))
    }

    pub fn dismiss(&mut self, id: u64) {
        self.items.retain(|toast| toast.id != id);
    }
}

/// Returns the first error in words, and how many more there were.
pub fn describe_errors(errors: &[FsError]) -> String {
    match errors {
        [] => String::new(),
        [error] => describe_error(error),
        [error, rest @ ..] => format!("{} And {} more.", describe_error(error), rest.len()),
    }
}

/// Returns an error in words, naming the item rather than its full path.
pub fn describe_error(error: &FsError) -> String {
    let name = error
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| error.path.display().to_string());
    let name = format!("\u{201c}{name}\u{201d}");
    match error.kind {
        FsErrorKind::NotFound => format!("{name} couldn't be found."),
        FsErrorKind::AlreadyExists => format!("An item named {name} already exists."),
        FsErrorKind::PermissionDenied => {
            format!("You don't have permission to access {name}.")
        }
        FsErrorKind::NotADirectory => format!("{name} isn't a folder."),
        FsErrorKind::IntoItself => format!("{name} can't be copied into itself."),
        FsErrorKind::Cancelled => format!("{name} was cancelled."),
        FsErrorKind::Unsupported | FsErrorKind::SourceRetained => sentence(&error.message),
        FsErrorKind::InvalidName | FsErrorKind::CrossDevice | FsErrorKind::Other => {
            format!("{name}: {}", sentence(&error.message))
        }
    }
}

/// Returns the text capitalized and ending with a full stop.
fn sentence(text: &str) -> String {
    let mut chars = text.trim().chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut sentence: String = first.to_uppercase().chain(chars).collect();
    if !sentence.ends_with(['.', '!', '?']) {
        sentence.push('.');
    }
    sentence
}
