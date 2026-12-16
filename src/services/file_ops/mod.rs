//! Safe file operations: pure planning (names, collisions, into-itself checks) and execution
//! through the `FileSystem` trait, so local and SFTP behave alike.
pub mod compress;
pub mod download_cache;
pub mod execute;
pub mod names;
pub mod plan;
pub mod progress;
