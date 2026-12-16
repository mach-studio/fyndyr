//! Protects the home Trash's payload and metadata from ordinary file operations.
//! An application policy, not a sandbox against concurrent path swaps.
use crate::file_systems::operations::{FileSystem, FsError, FsErrorKind, FsResult};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug)]
pub struct TrashProtection {
    root: PathBuf,
}

impl TrashProtection {
    pub fn for_current_user() -> Self {
        Self::from_files(crate::utils::get_os_trash())
    }

    /// `files` is the payload directory displayed by Fyndyr. On Linux the sibling info directory is protected too.
    pub fn from_files(files: PathBuf) -> Self {
        let root = if cfg!(target_os = "linux") {
            files.parent().unwrap_or(files.as_path()).to_path_buf()
        } else {
            files
        };
        Self { root }
    }

    /// Checks without filesystem I/O, for painting or hovering.
    pub fn contains(&self, path: &Path) -> bool {
        normalize(path).starts_with(normalize(&self.root))
    }

    /// Writing through a destination symlink affects its target.
    pub fn check_target(&self, fs: &dyn FileSystem, path: &Path) -> FsResult<()> {
        self.check(fs, path, true, false)
    }

    /// An entry's final symlink is itself the item, not its target.
    pub fn check_entry(&self, fs: &dyn FileSystem, path: &Path) -> FsResult<()> {
        self.check(fs, path, false, false)
    }

    /// Moving or deleting an ancestor would move or remove the whole bin too.
    pub fn check_removal(&self, fs: &dyn FileSystem, path: &Path) -> FsResult<()> {
        self.check(fs, path, false, true)
    }

    fn check(
        &self,
        fs: &dyn FileSystem,
        path: &Path,
        follow_final: bool,
        ancestors: bool,
    ) -> FsResult<()> {
        // Identical paths on a remote host aren't this user's Trash
        if !fs.is_local() {
            return Ok(());
        }
        if self.contains(path) {
            return Err(protected(path));
        }
        let root = resolve(&self.root).map_err(|e| FsError::from_io(e, &self.root))?;
        let resolved = if follow_final {
            resolve(path)
        } else if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
            let parent = if parent.as_os_str().is_empty() {
                Path::new(".")
            } else {
                parent
            };
            resolve(parent).map(|parent| parent.join(name))
        } else {
            resolve(path)
        }
        .map_err(|e| FsError::from_io(e, path))?;
        let aliased = identity_contains(&root, &resolved)
            .and_then(|inside| {
                if !inside && ancestors {
                    identity_contains(&resolved, &root)
                } else {
                    Ok(inside)
                }
            })
            .map_err(|e| FsError::from_io(e, path))?;
        if resolved.starts_with(&root) || (ancestors && root.starts_with(&resolved)) || aliased {
            Err(protected(path))
        } else {
            Ok(())
        }
    }
}

/// Compares directory identities, since casing and bind mounts can give the same folder different spellings.
#[cfg(unix)]
fn identity_contains(root: &Path, path: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let root = match fs::symlink_metadata(root) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let mut current = Some(path);
    while let Some(path) = current {
        match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.dev() == root.dev() && metadata.ino() == root.ino() => {
                return Ok(true);
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        current = path.parent();
    }
    Ok(false)
}

#[cfg(not(unix))]
fn identity_contains(_root: &Path, _path: &Path) -> io::Result<bool> {
    Ok(false)
}

pub fn protected(path: &Path) -> FsError {
    FsError::new(
        FsErrorKind::Unsupported,
        path,
        "Trash is read-only here. Copy items elsewhere to save a separate copy, \
         or use Empty Trash to erase the collection. On Linux, right-click a whole \
         item in the home Trash to Restore it. Per-item deletion is not available yet",
    )
}

fn normalize(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                result.pop();
            }
            other => result.push(other.as_os_str()),
        }
    }
    result
}

/// Resolves existing ancestors, including aliases, so a missing bin or new file still has a location.
/// Other errors must not disable protection.
fn resolve(path: &Path) -> io::Result<PathBuf> {
    let mut current = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let mut missing = Vec::new();
    loop {
        match fs::canonicalize(&current) {
            Ok(mut base) => {
                for name in missing.into_iter().rev() {
                    base.push(name);
                }
                return Ok(base);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // A dangling link isn't a missing folder that can be inferred
                if fs::symlink_metadata(&current).is_ok() {
                    return Err(error);
                }
                let Some(name) = current.file_name().map(|name| name.to_os_string()) else {
                    return Err(error);
                };
                missing.push(name);
                if !current.pop() {
                    return Err(error);
                }
            }
            Err(error) => return Err(error),
        }
    }
}
