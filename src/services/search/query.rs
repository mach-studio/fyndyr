use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Maximum number of results.
pub const DEFAULT_RESULT_LIMIT: usize = 5000;

/// What the search text is matched against.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SearchMode {
    /// Case-insensitive substring of the file name, like `find <dir> -iname '*text*'`.
    #[default]
    Name,
    /// Case-insensitive literal text inside the file, skipping binary files.
    Contents,
}

/// Where to search, like Finder's "This Mac" / current folder buttons.
/// Stored in settings.toml (`search_scope`) as "current_folder" or "this_computer".
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum SearchScope {
    /// The folder being viewed and its subfolders.
    #[default]
    #[serde(rename = "current_folder")]
    Folder,
    /// The whole computer the folder is on.
    #[serde(rename = "this_computer")]
    Computer,
}

impl SearchScope {
    /// Returns the search root for a search started in `folder`.
    pub fn root(self, folder: &Path) -> PathBuf {
        match self {
            SearchScope::Folder => folder.to_path_buf(),
            SearchScope::Computer => computer_root(folder),
        }
    }
}

/// Returns the root of the file system `folder` is on: `/` on Unix, the drive on Windows.
pub fn computer_root(folder: &Path) -> PathBuf {
    folder
        .ancestors()
        .last()
        .filter(|root| !root.as_os_str().is_empty())
        .unwrap_or(Path::new("/"))
        .to_path_buf()
}

/// A search of `root` and everything below it.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchQuery {
    pub root: PathBuf,
    pub text: String,
    pub mode: SearchMode,
    /// Includes hidden files and folders.
    pub include_hidden: bool,
    /// Includes read-only files.
    pub include_readonly: bool,
    pub limit: usize,
    /// Folders not to descend into (pseudo and network file systems).
    pub skip_paths: Vec<PathBuf>,
    /// Contents search skips files larger than this.
    pub max_content_size: Option<u64>,
}

impl SearchQuery {
    pub fn new(root: PathBuf, text: &str, mode: SearchMode) -> Self {
        Self {
            root,
            text: text.to_string(),
            mode,
            include_hidden: true,
            include_readonly: true,
            limit: DEFAULT_RESULT_LIMIT,
            skip_paths: Vec::new(),
            max_content_size: None,
        }
    }
}

/// How a search ended.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SearchOutcome {
    /// Number of results reported.
    pub found: usize,
    /// Stopped early because the result limit was reached.
    pub capped: bool,
}

/// Returns whether the file name contains `needle`, ignoring case. `needle` must be lowercase.
pub fn name_matches(name: &str, needle: &str) -> bool {
    name.to_lowercase().contains(needle)
}

pub fn is_hidden_name(name: &str) -> bool {
    name.starts_with('.')
}
