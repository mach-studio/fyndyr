use crate::file_systems::operations::{FsError, FsErrorKind, FsResult, RemoveStep};
use std::ffi::{CStr, CString, OsStr};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// Deletes `path` (a file, link or folder tree) without following links, telling `step` about each item.
///
/// Folders are opened relative to their parent (`openat` with `O_NOFOLLOW | O_DIRECTORY`) and
/// removed through that handle (`fstatat`, `unlinkat`), which avoids the `remove_dir_all` race
/// (CVE-2022-21658): a subfolder swapped for a link mid-deletion is never followed.
pub(crate) fn remove_tree(
    path: &Path,
    step: &mut dyn FnMut(RemoveStep<'_>) -> FsResult<()>,
) -> FsResult<()> {
    let name = path
        .file_name()
        .ok_or_else(|| FsError::new(FsErrorKind::InvalidName, path, "names no item to delete"))?;
    // The parent folder may be reached through links, as any path the user opens
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let parent_fd = open_dir(libc::AT_FDCWD, &c_name(parent.as_os_str(), path)?, true)
        .map_err(|e| FsError::from_io(e, parent))?;
    remove_at(&parent_fd, &c_name(name, path)?, path, step)
}

/// Removes `name` in the open folder `dir`; `path` is its full path, for progress and errors.
fn remove_at(
    dir: &OwnedFd,
    name: &CStr,
    path: &Path,
    step: &mut dyn FnMut(RemoveStep<'_>) -> FsResult<()>,
) -> FsResult<()> {
    step(RemoveStep::Starting(path))?;
    let is_dir = match lstat_at(dir, name) {
        Ok(mode) => (mode & libc::S_IFMT) == libc::S_IFDIR,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return step(RemoveStep::Removed(path)),
        Err(e) => return Err(FsError::from_io(e, path)),
    };
    if is_dir {
        match open_dir(dir.as_raw_fd(), name, false) {
            Ok(folder) => {
                for child in list(&folder).map_err(|e| FsError::from_io(e, path))? {
                    let child_path = path.join(OsStr::from_bytes(child.as_bytes()));
                    remove_at(&folder, &child, &child_path, step)?;
                }
                drop(folder);
                unlink_at(dir, name, libc::AT_REMOVEDIR).map_err(|e| FsError::from_io(e, path))?;
            }
            // Replaced by a link or file since it was looked at: removes that itself, never a link's target
            Err(e) if matches!(e.raw_os_error(), Some(libc::ELOOP | libc::ENOTDIR)) => {
                unlink_at(dir, name, 0).map_err(|e| FsError::from_io(e, path))?;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(FsError::from_io(e, path)),
        }
    } else {
        match unlink_at(dir, name, 0) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            // Replaced by a folder since it was looked at: left alone rather than deleting unseen contents
            Err(e) => return Err(FsError::from_io(e, path)),
        }
    }
    step(RemoveStep::Removed(path))
}

fn c_name(name: &OsStr, path: &Path) -> FsResult<CString> {
    CString::new(name.as_bytes())
        .map_err(|_| FsError::new(FsErrorKind::InvalidName, path, "contains a NUL byte"))
}

fn cvt(result: libc::c_int) -> io::Result<libc::c_int> {
    if result == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result)
    }
}

/// Opens a folder relative to `dir`; a link at `name` is refused (ELOOP) unless `follow`.
fn open_dir(dir: RawFd, name: &CStr, follow: bool) -> io::Result<OwnedFd> {
    let mut flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC;
    if !follow {
        flags |= libc::O_NOFOLLOW;
    }
    // SAFETY: `name` is NUL terminated and outlives the call
    let fd = cvt(unsafe { libc::openat(dir, name.as_ptr(), flags) })?;
    // SAFETY: the descriptor was just opened and is owned by nothing else
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// Returns the file type and mode of `name` in `dir`, without following a link.
fn lstat_at(dir: &OwnedFd, name: &CStr) -> io::Result<libc::mode_t> {
    let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: `name` is NUL terminated; `stat` is written by the call
    cvt(unsafe {
        libc::fstatat(
            dir.as_raw_fd(),
            name.as_ptr(),
            stat.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    })?;
    // SAFETY: fstatat succeeded, so `stat` is filled in
    Ok(unsafe { stat.assume_init() }.st_mode)
}

fn unlink_at(dir: &OwnedFd, name: &CStr, flags: libc::c_int) -> io::Result<()> {
    // SAFETY: `name` is NUL terminated and outlives the call
    cvt(unsafe { libc::unlinkat(dir.as_raw_fd(), name.as_ptr(), flags) }).map(|_| ())
}

/// Lists the names in an open folder (except "." and "..") through a duplicate of its handle, so the folder stays open.
fn list(folder: &OwnedFd) -> io::Result<Vec<CString>> {
    // SAFETY: duplicating an open descriptor; the copy is ours
    let fd = cvt(unsafe { libc::fcntl(folder.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 0) })?;
    // SAFETY: `fd` is a fresh duplicate; fdopendir takes it over
    let stream = unsafe { libc::fdopendir(fd) };
    if stream.is_null() {
        let error = io::Error::last_os_error();
        // SAFETY: fdopendir failed, so the duplicate is still ours to close
        unsafe { libc::close(fd) };
        return Err(error);
    }
    // readdir returns null at the end and on error; errno tells them apart
    let mut names = Vec::new();
    let result = loop {
        clear_errno();
        // SAFETY: `stream` is an open directory stream
        let entry = unsafe { libc::readdir(stream) };
        if entry.is_null() {
            let error = io::Error::last_os_error();
            break match error.raw_os_error() {
                Some(0) | None => Ok(()),
                Some(_) => Err(error),
            };
        }
        // SAFETY: readdir returned an entry whose name is NUL terminated
        let name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) };
        if name.to_bytes() != b"." && name.to_bytes() != b".." {
            names.push(name.to_owned());
        }
    };
    // SAFETY: closes the stream and the duplicate it owns
    unsafe { libc::closedir(stream) };
    result.map(|()| names)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn clear_errno() {
    // SAFETY: errno is this thread's own
    unsafe { *libc::__errno_location() = 0 };
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn clear_errno() {
    // SAFETY: errno is this thread's own
    unsafe { *libc::__error() = 0 };
}
