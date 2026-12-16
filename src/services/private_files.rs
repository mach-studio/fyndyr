//! Fyndyr's private files: the download cache, the data folder with fyndyr.db, and ~/.ssh/known_hosts.
//! Folders are made 0700 and files 0600, whatever the umask.
use std::fs;
use std::io;
use std::path::Path;

/// Owner-only folder permissions.
pub const PRIVATE_DIR_MODE: u32 = 0o700;
/// Owner-only file permissions.
pub const PRIVATE_FILE_MODE: u32 = 0o600;

/// Creates `path` (and missing parents) as a folder only its owner can open.
/// New folders are created 0700; an existing `path` is tightened to 0700. Existing parents are left as they are.
pub fn create_private_dir_all(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(PRIVATE_DIR_MODE);
    }
    builder.create(path)?;
    make_private(path, PRIVATE_DIR_MODE)
}

/// Creates one folder (with an existing parent) as 0700; succeeds if it is already a folder.
pub fn create_private_dir(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(PRIVATE_DIR_MODE);
    }
    match builder.create(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

/// Tightens an existing file to 0600, doing nothing if missing. Links are left alone.
pub fn make_file_private(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_file() => make_private(path, PRIVATE_FILE_MODE),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(unix)]
fn make_private(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    if meta.permissions().mode() & 0o7777 != mode {
        fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn make_private(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}
