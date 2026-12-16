pub mod entry;
pub mod executable;
pub mod kind;
pub mod local;
pub mod metadata;
pub mod operations;
pub mod remote;
#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
))]
mod remove_tree_at;
pub mod tagged_entries;

pub mod transfer_metadata;
