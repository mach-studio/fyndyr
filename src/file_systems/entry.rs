use crate::app::model::Fyndyr;
use crate::file_systems::executable::{self, Executable};
use crate::file_systems::kind::Kind;
use crate::file_systems::metadata::{LinkTarget, PathMetadata};
use std::borrow::Cow;
use std::fmt::Debug;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// The path and metadata of a local or remote file or directory.
#[derive(Clone, Debug, Default)]
pub struct FileSystemEntry {
    pub path: PathBuf,
    pub metadata: Option<PathMetadata>,
}

impl FileSystemEntry {
    pub fn new(path: PathBuf, metadata: Option<PathMetadata>) -> Self {
        Self { path, metadata }
    }

    /// Creates an entry from a local path and its metadata (of the link itself, if it is one),
    /// checking the start of a file that could be runnable.
    pub fn from_local(path: PathBuf, metadata: std::fs::Metadata) -> Self {
        let executable = executable::detect(&path, &metadata);
        let metadata = PathMetadata {
            executable,
            ..PathMetadata::from_local(metadata, &path)
        };
        Self {
            metadata: Some(metadata),
            path,
        }
    }

    /// Creates an entry from a remote path, with what it points to if it is a link.
    pub fn from_remote(path: PathBuf, stat: ssh2::FileStat, link: Option<LinkTarget>) -> Self {
        Self {
            path,
            metadata: Some(PathMetadata::from_remote(stat, link)),
        }
    }

    /// Returns the name to show, with non-UTF-8 bytes as U+FFFD; file operations always use `path`.
    pub fn name(&self) -> Cow<'_, str> {
        display_name(&self.path)
    }

    pub fn modified(&self) -> i64 {
        self.metadata.as_ref().map(|m| m.modified).unwrap_or(0)
    }

    pub fn size(&self) -> u64 {
        self.metadata.as_ref().map(|m| m.size).unwrap_or(0)
    }

    /// Returns whether this is a folder or a symbolic link to one.
    pub fn is_dir(&self) -> bool {
        self.is_real_dir() || self.link_target() == Some(LinkTarget::Dir)
    }

    /// Returns whether this is a folder itself, not a link to one.
    /// Tree walks (expanding, scanning, searching, copying) only enter these, so a link back to an ancestor can't loop.
    pub fn is_real_dir(&self) -> bool {
        self.metadata.as_ref().is_some_and(|m| m.is_dir)
    }

    pub fn is_symlink(&self) -> bool {
        self.link_target().is_some()
    }

    /// Returns what a symbolic link points to, or `None` if this is not a link.
    pub fn link_target(&self) -> Option<LinkTarget> {
        self.metadata.as_ref().and_then(|m| m.link)
    }

    /// Returns whether this is a broken symbolic link, which is shown as a dimmed file.
    pub fn is_broken_link(&self) -> bool {
        self.link_target() == Some(LinkTarget::Missing)
    }

    /// Returns the kind, from the listing's metadata, so nothing is looked up on disk and remote folders count too.
    /// A link takes the kind of its target, like a Finder alias; a broken one is a plain file.
    /// A local file found runnable is an application or a script, whatever its name.
    pub fn kind(&self) -> Kind {
        match &self.metadata {
            _ if self.is_dir() => Kind::Folder,
            _ if self.is_broken_link() => Kind::File,
            Some(metadata) => match metadata.executable {
                Some(Executable::Application) => Kind::Application,
                Some(Executable::Script) => Kind::Script,
                None => Kind::from_extension(&self.path),
            },
            // Not known to be a folder (see `is_dir`)
            None => Kind::from_extension(&self.path),
        }
    }

    pub fn is_expanded(&self, model: &Fyndyr) -> bool {
        model.expanded_entries.contains(&self.path)
    }

    /// Returns the number of folders between `root` and this entry; 0 for an item in `root`.
    pub fn depth_below(&self, root: &Path) -> usize {
        self.path
            .ancestors()
            .skip(1)
            .position(|folder| folder == root)
            .unwrap_or_else(|| self.path.ancestors().count().saturating_sub(1))
    }

    pub fn is_readonly(&self) -> bool {
        self.metadata
            .as_ref()
            .map(PathMetadata::is_readonly)
            .unwrap_or(false)
    }

    pub fn is_hidden(&self) -> bool {
        self.path
            .file_name()
            .map(|name| name.as_encoded_bytes().starts_with(b"."))
            .unwrap_or(false)
    }
}

impl PartialEq for FileSystemEntry {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

impl Eq for FileSystemEntry {}

impl Hash for FileSystemEntry {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.path.hash(state);
    }
}

/// Returns the last part of `path` as text to show, with non-UTF-8 bytes as U+FFFD; empty for a path with no name (`/`).
pub fn display_name(path: &Path) -> Cow<'_, str> {
    path.file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default()
}
