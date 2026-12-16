//! Metadata carried separately from file contents. Local ACLs and xattrs are never
//! inferred from SFTP data or applied to downloaded previews.
use crate::file_systems::metadata::PathMetadata;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct TransferMetadata {
    pub basic: PathMetadata,
    pub local: Option<LocalMetadata>,
}

#[derive(Clone, Debug)]
pub struct LocalMetadata {
    pub source: PathBuf,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub accessed: (i64, i64),
    pub modified: (i64, i64),
    pub attributes: Vec<(Vec<u8>, Vec<u8>)>,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod native {
    use super::{LocalMetadata, TransferMetadata};
    use crate::file_systems::metadata::PathMetadata;
    use std::ffi::{CStr, CString};
    use std::fs;
    use std::io;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
    use std::path::Path;

    fn c_path(path: &Path) -> io::Result<CString> {
        CString::new(path.as_os_str().as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains NUL"))
    }

    fn check(result: libc::c_int) -> io::Result<()> {
        if result == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    // Uses no-follow APIs, so a link's metadata stays on the link. Ancestor-path races are outside this guarantee.
    unsafe fn list(path: &CStr, data: *mut libc::c_char, size: usize) -> libc::ssize_t {
        #[cfg(target_os = "linux")]
        // SAFETY: the caller supplies a live C string and writable buffer of size bytes.
        unsafe {
            libc::llistxattr(path.as_ptr(), data, size)
        }
        #[cfg(target_os = "macos")]
        // SAFETY: same buffer contract; XATTR_NOFOLLOW addresses the link itself.
        unsafe {
            libc::listxattr(path.as_ptr(), data, size, libc::XATTR_NOFOLLOW)
        }
    }

    unsafe fn get(path: &CStr, name: &CStr, data: *mut libc::c_void, size: usize) -> libc::ssize_t {
        #[cfg(target_os = "linux")]
        // SAFETY: both strings are live; the buffer is writable for size bytes.
        unsafe {
            libc::lgetxattr(path.as_ptr(), name.as_ptr(), data, size)
        }
        #[cfg(target_os = "macos")]
        // SAFETY: same buffer contract; position zero reads the entire attribute.
        unsafe {
            libc::getxattr(
                path.as_ptr(),
                name.as_ptr(),
                data,
                size,
                0,
                libc::XATTR_NOFOLLOW,
            )
        }
    }

    fn set(path: &CStr, name: &CStr, value: &[u8]) -> io::Result<()> {
        #[cfg(target_os = "linux")]
        // SAFETY: both strings and value's size-byte buffer remain live for the call.
        let result = unsafe {
            libc::lsetxattr(
                path.as_ptr(),
                name.as_ptr(),
                value.as_ptr().cast(),
                value.len(),
                0,
            )
        };
        #[cfg(target_os = "macos")]
        // SAFETY: same buffer contract; no-follow avoids writing through a symlink.
        let result = unsafe {
            libc::setxattr(
                path.as_ptr(),
                name.as_ptr(),
                value.as_ptr().cast(),
                value.len(),
                0,
                libc::XATTR_NOFOLLOW,
            )
        };
        check(result)
    }

    fn remove(path: &CStr, name: &CStr) -> io::Result<()> {
        #[cfg(target_os = "linux")]
        // SAFETY: both NUL-terminated strings remain live during the call.
        let result = unsafe { libc::lremovexattr(path.as_ptr(), name.as_ptr()) };
        #[cfg(target_os = "macos")]
        // SAFETY: both strings remain live; metadata of the link itself is removed.
        let result =
            unsafe { libc::removexattr(path.as_ptr(), name.as_ptr(), libc::XATTR_NOFOLLOW) };
        check(result)
    }

    // Retries size queries if attributes change concurrently; refuses huge metadata to bound allocation.
    fn read_sized(mut read: impl FnMut(*mut u8, usize) -> libc::ssize_t) -> io::Result<Vec<u8>> {
        for _ in 0..4 {
            let size = read(std::ptr::null_mut(), 0);
            if size < 0 {
                return Err(io::Error::last_os_error());
            }
            if size > 16 * 1024 * 1024 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "extended metadata exceeds 16 MiB",
                ));
            }
            if size == 0 {
                return Ok(Vec::new());
            }
            let mut buffer = vec![0u8; size as usize];
            let count = read(buffer.as_mut_ptr(), buffer.len());
            if count >= 0 {
                if count as usize > buffer.len() {
                    continue;
                }
                buffer.truncate(count as usize);
                return Ok(buffer);
            }
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(libc::ERANGE) {
                return Err(error);
            }
        }
        Err(io::Error::other("extended metadata kept changing"))
    }

    pub(super) fn attributes(path: &CStr) -> io::Result<Vec<(Vec<u8>, Vec<u8>)>> {
        // SAFETY: read_sized supplies a live buffer or null for the size query.
        let names = match read_sized(|data, size| unsafe { list(path, data.cast(), size) }) {
            Ok(names) => names,
            Err(error) if error.raw_os_error() == Some(libc::ENOTSUP) => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut result = Vec::new();
        let mut total = 0usize;
        for name in names
            .split(|byte| *byte == 0)
            .filter(|name| !name.is_empty())
        {
            let key = CString::new(name).map_err(io::Error::other)?;
            // SAFETY: key and path remain live; read_sized supplies the buffer.
            let value = read_sized(|data, size| unsafe { get(path, &key, data.cast(), size) })?;
            total = total.saturating_add(value.len());
            if total > 64 * 1024 * 1024 {
                return Err(io::Error::other("extended metadata exceeds 64 MiB total"));
            }
            result.push((name.to_vec(), value));
        }
        result.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(result)
    }

    pub(super) fn capture(path: &Path) -> io::Result<TransferMetadata> {
        let metadata = fs::symlink_metadata(path)?;
        let attributes = attributes(&c_path(path)?)?;
        Ok(TransferMetadata {
            basic: PathMetadata::from_local(metadata.clone(), path),
            local: Some(LocalMetadata {
                source: path.to_path_buf(),
                mode: metadata.mode(),
                uid: metadata.uid(),
                gid: metadata.gid(),
                accessed: (metadata.atime(), metadata.atime_nsec()),
                modified: (metadata.mtime(), metadata.mtime_nsec()),
                attributes,
            }),
        })
    }

    fn copy_attribute(name: &[u8], strict: bool) -> bool {
        // Copies don't inherit Linux capabilities or security labels; moves must keep them or fail, keeping the original.
        strict || !(name.starts_with(b"security.") || name.starts_with(b"trusted."))
    }

    fn apply_attributes(path: &CStr, source: &LocalMetadata, strict: bool) -> io::Result<()> {
        let before = attributes(path)?;
        for (name, _) in &before {
            if copy_attribute(name, strict) && !source.attributes.iter().any(|(key, _)| key == name)
            {
                remove(
                    path,
                    &CString::new(name.as_slice()).map_err(io::Error::other)?,
                )?;
            }
        }
        for (name, value) in &source.attributes {
            if !copy_attribute(name, strict) {
                continue;
            }
            if before.iter().any(|(key, old)| key == name && old == value) {
                continue;
            }
            set(
                path,
                &CString::new(name.as_slice()).map_err(io::Error::other)?,
                value,
            )?;
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn copy_macos_acl(from: &Path, to: &CStr) -> io::Result<()> {
        // Darwin copyfile.h: ACL only, no recursion, and neither final component is followed.
        unsafe extern "C" {
            fn copyfile(
                from: *const libc::c_char,
                to: *const libc::c_char,
                state: *mut libc::c_void,
                flags: u32,
            ) -> libc::c_int;
        }
        let from = c_path(from)?;
        const ACL_NOFOLLOW: u32 = 1 | (1 << 18) | (1 << 19);
        // SAFETY: paths remain live, state is null as allowed by copyfile(3),
        // and the flags request only ACLs on these two existing entries.
        check(unsafe {
            copyfile(
                from.as_ptr(),
                to.as_ptr(),
                std::ptr::null_mut(),
                ACL_NOFOLLOW,
            )
        })
    }

    pub(super) fn times(path: &CStr, accessed: (i64, i64), modified: (i64, i64)) -> io::Result<()> {
        let values = [
            libc::timespec {
                tv_sec: accessed.0 as libc::time_t,
                tv_nsec: accessed.1 as _,
            },
            libc::timespec {
                tv_sec: modified.0 as libc::time_t,
                tv_nsec: modified.1 as _,
            },
        ];
        // SAFETY: path is live and values holds exactly two timespecs. No-follow
        // updates a symlink's own timestamps, never those of its target.
        check(unsafe {
            libc::utimensat(
                libc::AT_FDCWD,
                path.as_ptr(),
                values.as_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            )
        })
    }

    pub(super) fn apply(path: &Path, metadata: &TransferMetadata, strict: bool) -> io::Result<()> {
        let target = c_path(path)?;
        let current = fs::symlink_metadata(path)?;
        let is_link = current.is_symlink();
        let opened = if is_link {
            None
        } else {
            let file = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(path)?;
            let stat = file.metadata()?;
            if (!stat.is_file() && !stat.is_dir())
                || stat.dev() != current.dev()
                || stat.ino() != current.ino()
            {
                return Err(io::Error::other(
                    "destination changed while preserving metadata",
                ));
            }
            Some(file)
        };
        let (accessed, modified) = if let Some(local) = &metadata.local {
            if strict && (current.uid() != local.uid || current.gid() != local.gid) {
                // SAFETY: the path is live; lchown changes the link itself.
                check(unsafe { libc::lchown(target.as_ptr(), local.uid, local.gid) })?;
            }
            apply_attributes(&target, local, strict)?;
            #[cfg(target_os = "macos")]
            copy_macos_acl(&local.source, &target)?;
            if !is_link {
                // Copies keep the umask restrictions from creation; moves reproduce the source's bits.
                let mode = if strict {
                    local.mode & 0o7777
                } else {
                    current.mode() & local.mode & 0o777
                };
                let file = opened
                    .as_ref()
                    .ok_or_else(|| io::Error::other("destination is not open"))?;
                file.set_permissions(fs::Permissions::from_mode(mode))?;
            }
            (local.accessed, local.modified)
        } else {
            if strict {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "the source filesystem cannot supply complete move metadata",
                ));
            }
            ((metadata.basic.accessed, 0), (metadata.basic.modified, 0))
        };
        times(&target, accessed, modified)?;
        let final_identity = fs::symlink_metadata(path)?;
        if final_identity.dev() != current.dev() || final_identity.ino() != current.ino() {
            return Err(io::Error::other(
                "destination changed while preserving metadata",
            ));
        }
        if strict {
            let source = metadata
                .local
                .as_ref()
                .ok_or_else(|| io::Error::other("missing local metadata"))?;
            let final_stat = fs::symlink_metadata(path)?;
            if final_stat.uid() != source.uid
                || final_stat.gid() != source.gid
                || (!is_link && final_stat.mode() & 0o7777 != source.mode & 0o7777)
            {
                return Err(io::Error::other(
                    "destination did not retain ownership or permissions",
                ));
            }
            // Setting the mode can change the Linux ACL mask; verifies the final ACL and xattrs before the original may be deleted.
            if attributes(&target)? != source.attributes {
                return Err(io::Error::other(
                    "destination did not retain extended attributes or ACLs",
                ));
            }
            if let Some(file) = &opened {
                file.sync_all()?;
            }
            if let Some(parent) = path.parent() {
                fs::File::open(parent)?.sync_all()?;
            }
        }
        Ok(())
    }
}

pub fn capture(
    path: &std::path::Path,
) -> crate::file_systems::operations::FsResult<TransferMetadata> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        native::capture(path)
            .map_err(|e| crate::file_systems::operations::FsError::from_io(e, path))
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        Err(crate::file_systems::operations::FsError::unsupported(
            path,
            "local metadata preservation",
        ))
    }
}

pub fn apply(
    path: &std::path::Path,
    metadata: &TransferMetadata,
    strict: bool,
) -> crate::file_systems::operations::FsResult<()> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        native::apply(path, metadata, strict)
            .map_err(|e| crate::file_systems::operations::FsError::from_io(e, path))
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (metadata, strict);
        Err(crate::file_systems::operations::FsError::unsupported(
            path,
            "local metadata preservation",
        ))
    }
}
