use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::operations::{FileSystem, FsErrorKind, FsResult};
use crate::services::sort::apply::sort_file_system_entries;
use crate::services::sort::state::SortState;
use crate::ui::path::list::sort_column::EntriesSortColumn;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Returns the entries of `root`, each expanded folder followed by its own entries.
/// Fails only if `root` can't be listed; an unreadable expanded folder is shown without children.
pub fn list_tree(
    fs: &dyn FileSystem,
    root: &Path,
    expanded: &HashSet<PathBuf>,
    sort: &SortState<EntriesSortColumn>,
) -> FsResult<Vec<FileSystemEntry>> {
    let mut entries = fs.list_dir(root)?;
    sort_file_system_entries(&mut entries, sort);

    let mut result = Vec::with_capacity(entries.len());
    for entry in entries {
        let expand = entry.is_real_dir() && expanded.contains(&entry.path);
        let path = entry.path.clone();
        result.push(entry);
        if expand {
            match list_tree(fs, &path, expanded, sort) {
                Ok(children) => result.extend(children),
                Err(e) => tracing::warn!("Couldn't list the expanded folder: {e}"),
            }
        }
    }
    Ok(result)
}

/// Forgets expanded folders missing from a folder just listed (`root` or a listed expanded folder).
/// Folders match by path, so changed sizes or dates keep them open, and those inside a collapsed folder stay remembered.
pub fn retain_listed_expansions(
    expanded: &mut HashSet<PathBuf>,
    root: &Path,
    listed: &[FileSystemEntry],
) {
    let listed_dirs: HashSet<&Path> = listed
        .iter()
        .filter(|entry| entry.is_real_dir())
        .map(|entry| entry.path.as_path())
        .collect();
    let open: HashSet<PathBuf> = expanded
        .iter()
        .filter(|path| listed_dirs.contains(path.as_path()))
        .cloned()
        .collect();
    expanded.retain(|path| {
        let parent_listed = path
            .parent()
            .is_some_and(|parent| parent == root || open.contains(parent));
        !parent_listed || listed_dirs.contains(path.as_path())
    });
}

/// Drops items of folders no longer expanded, so a list kept on screen while relisting matches the arrows.
pub fn drop_collapsed_children(
    entries: &mut Vec<FileSystemEntry>,
    root: &Path,
    expanded: &HashSet<PathBuf>,
) {
    entries.retain(|entry| {
        entry
            .path
            .ancestors()
            .skip(1)
            .take_while(|folder| *folder != root)
            .all(|folder| expanded.contains(folder))
    });
}

/// Returns whether a listing failed because the folder is gone or no longer a folder.
pub fn folder_is_gone(kind: FsErrorKind) -> bool {
    matches!(kind, FsErrorKind::NotFound | FsErrorKind::NotADirectory)
}

/// Returns the parent folder, if there is one with a different path.
pub fn parent_folder(path: &Path) -> Option<PathBuf> {
    let parent = path.parent()?;
    if parent.as_os_str().is_empty() || parent == path {
        None
    } else {
        Some(parent.to_path_buf())
    }
}

/// Returns whether `path` is `ancestor` or inside it.
pub fn is_at_or_under(path: &Path, ancestor: &Path) -> bool {
    path == ancestor || path.starts_with(ancestor)
}

/// Returns the child of `ancestor` that contains `descendant`, or `None` if `descendant` isn't under it.
pub fn first_child_on_path(ancestor: &Path, descendant: &Path) -> Option<PathBuf> {
    let rest = descendant.strip_prefix(ancestor).ok()?;
    let first = rest.components().next()?;
    Some(ancestor.join(first))
}

/// Lists `root`, or the nearest existing ancestor. Returns the path actually listed with its entries,
/// or the last error if nothing up to the filesystem root could be listed.
pub fn list_existing_folder(
    fs: &dyn FileSystem,
    root: &Path,
    expanded: &HashSet<PathBuf>,
    sort: &SortState<EntriesSortColumn>,
) -> (PathBuf, FsResult<Vec<FileSystemEntry>>) {
    let mut current = root.to_path_buf();
    loop {
        match list_tree(fs, &current, expanded, sort) {
            Ok(entries) => return (current, Ok(entries)),
            Err(error) if folder_is_gone(error.kind) => match parent_folder(&current) {
                Some(parent) => current = parent,
                None => return (current, Err(error)),
            },
            Err(error) => return (current, Err(error)),
        }
    }
}
