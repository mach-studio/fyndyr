use crate::file_systems::entry::FileSystemEntry;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum HoverTarget {
    Favorite(usize),
    Host(String),
    Network,
    Trash,
    Entry(FileSystemEntry),
    /// The file list or icon grid.
    List,
    /// A step of the path bar.
    PathSegment(PathBuf),
    /// A volume on the host view, by its mount point.
    Drive(String),
}
