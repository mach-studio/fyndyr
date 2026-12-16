use crate::utils::{build_sftp_path, format_size, with_commas};
use std::path::{Component, Path, PathBuf};

/// Label shown instead of path components that don't fit.
pub const ELLIPSIS: &str = "\u{2026}";

/// Room an icon and the chevron after it take, in characters.
pub const CRUMB_OVERHEAD_CHARS: usize = 5;

/// One step of the path bar: its label and the location it opens.
#[derive(Clone, Debug, PartialEq)]
pub struct PathComponent {
    pub label: String,
    pub path: PathBuf,
}

/// Returns the path bar for a location: the root (labelled `root_label`) followed by each folder down to it.
/// SFTP locations keep their host in every component's path.
pub fn breadcrumb(location: &Path, root_label: &str) -> Vec<PathComponent> {
    let location = location.to_string_lossy();
    let (host, fs_path) = match location.strip_prefix("sftp://") {
        Some(rest) => match rest.find('/') {
            Some(slash) => (Some(&rest[..slash]), &rest[slash..]),
            None => (Some(rest), "/"),
        },
        None => (None, location.as_ref()),
    };
    let to_path = |fs_path: &Path| match host {
        Some(host) => build_sftp_path(host, &fs_path.to_string_lossy()),
        None => fs_path.to_path_buf(),
    };

    let mut current = PathBuf::from("/");
    let mut components = vec![PathComponent {
        label: root_label.to_string(),
        path: to_path(&current),
    }];
    for component in Path::new(fs_path).components() {
        if let Component::Normal(name) = component {
            current.push(name);
            components.push(PathComponent {
                label: name.to_string_lossy().into_owned(),
                path: to_path(&current),
            });
        }
    }
    components
}

/// Shortens the path bar to about `max_chars` like Finder: first collapsing middle folders to an ellipsis,
/// then truncating the current folder's name.
pub fn elide(mut components: Vec<PathComponent>, max_chars: usize) -> Vec<PathComponent> {
    let width = |components: &[PathComponent]| -> usize {
        components
            .iter()
            .map(|c| c.label.chars().count() + CRUMB_OVERHEAD_CHARS)
            .sum()
    };

    // Collapses from the root side, keeping the root and last component
    let mut index = 1;
    while width(&components) > max_chars && index + 1 < components.len() {
        components[index].label = ELLIPSIS.to_string();
        index += 1;
    }

    let overflow = width(&components).saturating_sub(max_chars);
    if overflow > 0 {
        if let Some(last) = components.last_mut() {
            let keep = last.label.chars().count().saturating_sub(overflow + 1);
            if keep < last.label.chars().count() {
                last.label = last.label.chars().take(keep.max(1)).collect::<String>() + ELLIPSIS;
            }
        }
    }
    components
}

/// Returns "1 item", "18 items", "1,234 items".
pub fn items_text(count: usize) -> String {
    if count == 1 {
        "1 item".to_string()
    } else {
        format!("{} items", with_commas(count as u64))
    }
}

/// Returns "18 items, 242.16 GB available", or just the items if free space is unknown.
pub fn status_text(count: usize, available: Option<u64>) -> String {
    match available {
        Some(bytes) => format!("{}, {} available", items_text(count), format_size(bytes)),
        None => items_text(count),
    }
}
