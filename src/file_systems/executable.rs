//! Detects runnable local files from their mode and first bytes.
//!
//! An executable file must also start like a program (ELF or a `#!` script), so a document that
//! merely has an execute bit (common on FAT and NTFS mounts) stays a document. An AppImage counts
//! without its execute bit (downloads lack it), as does a desktop launcher.
//!
//! Only listings check, off the UI thread, and only candidate files; the result is kept in the entry's metadata.

use std::fs::{File, Metadata};
use std::io::Read;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

/// What a runnable file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Executable {
    /// A program (ELF), an AppImage or a desktop launcher.
    Application,
    /// An executable `#!` script.
    Script,
}

/// Enough for a magic number or a `#!`.
const HEAD_BYTES: u64 = 64;
/// A launcher's `Type` can follow many translated names.
const DESKTOP_BYTES: u64 = 16 * 1024;
const ELF_MAGIC: &[u8] = b"\x7fELF";

/// Returns what `path` is if it is runnable. `metadata` describes `path` itself; a link is judged by its target.
pub fn detect(path: &Path, metadata: &Metadata) -> Option<Executable> {
    let target;
    let metadata = if metadata.is_symlink() {
        target = std::fs::metadata(path).ok()?;
        &target
    } else {
        metadata
    };
    // Never a folder, device or pipe (opening a pipe could block forever)
    if !metadata.is_file() || metadata.len() == 0 {
        return None;
    }

    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("desktop") => {
            let head = read_head(path, DESKTOP_BYTES)?;
            return is_application_launcher(&head).then_some(Executable::Application);
        }
        Some("appimage") => {
            let head = read_head(path, HEAD_BYTES)?;
            return head
                .starts_with(ELF_MAGIC)
                .then_some(Executable::Application);
        }
        _ => {}
    }

    if metadata.permissions().mode() & 0o111 == 0 {
        return None;
    }
    from_head(&read_head(path, HEAD_BYTES)?)
}

/// Returns what an executable file's first bytes say it is.
fn from_head(head: &[u8]) -> Option<Executable> {
    if head.starts_with(ELF_MAGIC) {
        Some(Executable::Application)
    } else if head.starts_with(b"#!") {
        Some(Executable::Script)
    } else {
        None
    }
}

/// Returns whether a desktop entry file's `[Desktop Entry]` group (always the first) says `Type=Application`.
fn is_application_launcher(contents: &[u8]) -> bool {
    let text = String::from_utf8_lossy(contents);
    let mut lines = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    if lines.next() != Some("[Desktop Entry]") {
        return false;
    }
    lines
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .any(|(key, value)| key.trim() == "Type" && value.trim() == "Application")
}

/// Reads up to `limit` bytes from the start of the file, without blocking if it was swapped for a pipe,
/// and without updating its access time where the system allows.
fn read_head(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let mut head = Vec::new();
    open(path)?.take(limit).read_to_end(&mut head).ok()?;
    Some(head)
}

fn open(path: &Path) -> Option<File> {
    let open = |flags| {
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(flags)
            .open(path)
    };
    #[cfg(target_os = "linux")]
    {
        // Only the owner may ask for this
        if let Ok(file) = open(libc::O_NONBLOCK | libc::O_NOATIME) {
            return Some(file);
        }
    }
    open(libc::O_NONBLOCK).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn write(dir: &Path, name: &str, contents: &[u8], mode: u32) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, contents).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        path
    }

    fn detected(path: &Path) -> Option<Executable> {
        detect(path, &fs::symlink_metadata(path).unwrap())
    }

    const ELF: &[u8] = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0>\0";
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    #[test]
    fn an_executable_elf_file_is_an_application() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "tool", ELF, 0o755);
        assert_eq!(detected(&path), Some(Executable::Application));
    }

    #[test]
    fn an_executable_shebang_file_is_a_script() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "build", b"#!/bin/sh\necho hi\n", 0o700);
        assert_eq!(detected(&path), Some(Executable::Script));
    }

    #[test]
    fn executable_text_without_a_shebang_is_not_runnable() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "notes", b"just some notes\n", 0o755);
        assert_eq!(detected(&path), None);
    }

    #[test]
    fn an_executable_png_is_not_runnable() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "photo.png", PNG, 0o777);
        assert_eq!(detected(&path), None);
    }

    #[test]
    fn elf_without_an_execute_bit_is_not_runnable() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "libthing.o", ELF, 0o644);
        assert_eq!(detected(&path), None);
    }

    #[test]
    fn an_appimage_needs_no_execute_bit() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "Tool-x86_64.AppImage", ELF, 0o644);
        assert_eq!(detected(&path), Some(Executable::Application));
        let fake = write(dir.path(), "Fake.AppImage", b"not elf", 0o755);
        assert_eq!(detected(&fake), None);
    }

    #[test]
    fn an_application_launcher_is_an_application() {
        let dir = tempfile::tempdir().unwrap();
        let launcher = b"# comment\n\n[Desktop Entry]\nName=Tool\nType = Application\nExec=tool\n";
        let path = write(dir.path(), "tool.desktop", launcher, 0o644);
        assert_eq!(detected(&path), Some(Executable::Application));

        let link = b"[Desktop Entry]\nType=Link\nURL=https://example.com\n";
        let path = write(dir.path(), "site.desktop", link, 0o644);
        assert_eq!(detected(&path), None);

        // Type is only read from the [Desktop Entry] group
        let action = b"[Desktop Entry]\nType=Link\n[Desktop Action new]\nType=Application\n";
        let path = write(dir.path(), "action.desktop", action, 0o644);
        assert_eq!(detected(&path), None);

        let not_first = b"[Other]\nType=Application\n";
        let path = write(dir.path(), "other.desktop", not_first, 0o644);
        assert_eq!(detected(&path), None);
    }

    #[test]
    fn a_link_is_what_it_points_to() {
        let dir = tempfile::tempdir().unwrap();
        let tool = write(dir.path(), "tool", ELF, 0o755);
        let link = dir.path().join("tool-link");
        std::os::unix::fs::symlink(&tool, &link).unwrap();
        assert_eq!(detected(&link), Some(Executable::Application));

        let broken = dir.path().join("broken");
        std::os::unix::fs::symlink(dir.path().join("missing"), &broken).unwrap();
        assert_eq!(detected(&broken), None);
    }

    #[test]
    fn folders_and_empty_files_are_not_runnable() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("bin");
        fs::create_dir(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(detected(&folder), None);
        let empty = write(dir.path(), "empty", b"", 0o755);
        assert_eq!(detected(&empty), None);
    }

    #[test]
    fn an_unreadable_executable_is_not_runnable() {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "secret", ELF, 0o111);
        // Root reads it anyway
        let readable = File::open(&path).is_ok();
        assert_eq!(detected(&path).is_some(), readable);
    }

    #[test]
    fn only_the_start_of_a_file_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let mut contents = b"#!/usr/bin/env python3\n".to_vec();
        contents.resize(1024 * 1024, b'x');
        let path = write(dir.path(), "big", &contents, 0o755);
        assert_eq!(read_head(&path, HEAD_BYTES).unwrap().len(), 64);
        assert_eq!(detected(&path), Some(Executable::Script));
    }
}
