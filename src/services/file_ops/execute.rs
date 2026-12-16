use crate::file_systems::local::{rename_no_replace, FileSystemLocal};
use crate::file_systems::operations::{
    copied_mode, EntryType, FileSystem, FileWriter, FsError, FsErrorKind, FsResult, RemoveStep,
    DEFAULT_FILE_MODE,
};
use crate::services::file_ops::download_cache::{prepare_download_folder, quarantine_download};
use crate::services::file_ops::names::{untitled_name, validate_file_name};
use crate::services::file_ops::plan::{plan_transfer, Transfer, TransferSource};
use crate::services::file_ops::progress::{CancelFlag, JobProgress};
use crate::services::trash_protection::TrashProtection;
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

/// How much of a file is copied between progress reports and cancel checks.
const CHUNK_SIZE: usize = 256 * 1024;

/// What a batch of operations did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TransferReport {
    /// Where completed copies and renames ended up, including copies whose move is incomplete because its source was kept (see `errors`).
    pub created: Vec<PathBuf>,
    pub errors: Vec<FsError>,
    /// Stopped by the user before the end.
    pub cancelled: bool,
}

impl TransferReport {
    pub fn failed(error: FsError) -> Self {
        Self {
            errors: vec![error],
            ..Default::default()
        }
    }

    /// Records a stop before the first item: cancelled if the user cancelled, otherwise failed.
    pub fn stopped(error: FsError) -> Self {
        if error.kind == FsErrorKind::Cancelled {
            Self {
                cancelled: true,
                ..Default::default()
            }
        } else {
            Self::failed(error)
        }
    }
}

/// Saved directory times, as (Unix seconds, nanoseconds).
struct DirectoryTimes {
    accessed: (i64, i64),
    modified: (i64, i64),
}

/// Copies (and deletes) one item at a time, keeping progress up to date.
struct Worker<'a, F: FnMut(&JobProgress)> {
    from: &'a dyn FileSystem,
    to: &'a dyn FileSystem,
    cancel: &'a CancelFlag,
    on_progress: F,
    progress: JobProgress,
    buffer: Vec<u8>,
    // Preparing progress lists directories, which can change their times, so saves them first
    directory_times: HashMap<PathBuf, DirectoryTimes>,
    trash_protection: TrashProtection,
    /// The current step's top-level item exists at its destination, so a failure must remove it.
    root_created: bool,
    /// Downloading to open: links are never created at the destination (see `copy_tree`).
    downloading: bool,
    /// Syncs each file written during cross-device move attempts and downloads before reporting it (see `FileWriter::sync`).
    sync_writes: bool,
}

impl<'a, F: FnMut(&JobProgress)> Worker<'a, F> {
    fn new(
        from: &'a dyn FileSystem,
        to: &'a dyn FileSystem,
        cancel: &'a CancelFlag,
        on_progress: F,
    ) -> Self {
        Self {
            from,
            to,
            cancel,
            on_progress,
            progress: JobProgress {
                preparing: true,
                ..Default::default()
            },
            buffer: Vec::new(),
            directory_times: HashMap::new(),
            trash_protection: TrashProtection::for_current_user(),
            root_created: false,
            downloading: false,
            sync_writes: false,
        }
    }

    fn report(&mut self) {
        (self.on_progress)(&self.progress);
    }

    fn check_cancel(&self, path: &Path) -> FsResult<()> {
        if self.cancel.is_cancelled() {
            Err(FsError::cancelled(path))
        } else {
            Ok(())
        }
    }

    fn item_done(&mut self) {
        self.progress.items_done += 1;
        self.report();
    }

    /// Counts the items and bytes under each path on the source file system. Unreadable folders are skipped; the copy reports them.
    fn measure<'p>(&mut self, paths: impl IntoIterator<Item = &'p Path>) -> FsResult<()> {
        let mut pending: Vec<PathBuf> = Vec::new();
        for path in paths {
            self.check_cancel(path)?;
            self.progress.items_total += 1;
            match self.from.entry_type(path) {
                Ok(Some(EntryType::Dir)) => pending.push(path.to_path_buf()),
                Ok(Some(EntryType::File)) => {
                    if let Ok(Some(metadata)) = self.from.metadata(path) {
                        self.progress.bytes_total += metadata.size;
                    }
                }
                _ => {}
            }
        }
        while let Some(folder) = pending.pop() {
            self.check_cancel(&folder)?;
            if !self.downloading {
                if let Ok(metadata) = self.from.capture_transfer_metadata(&folder) {
                    let times = metadata
                        .local
                        .as_ref()
                        .map(|m| DirectoryTimes {
                            accessed: m.accessed,
                            modified: m.modified,
                        })
                        .unwrap_or(DirectoryTimes {
                            accessed: (metadata.basic.accessed, 0),
                            modified: (metadata.basic.modified, 0),
                        });
                    self.directory_times.insert(folder.clone(), times);
                }
            }
            for entry in self.from.list_dir(&folder).unwrap_or_default() {
                self.progress.items_total += 1;
                // Links are copied as links, so their targets aren't counted
                match &entry.metadata {
                    _ if entry.is_symlink() => {}
                    Some(metadata) if metadata.is_dir => pending.push(entry.path),
                    Some(metadata) => self.progress.bytes_total += metadata.size,
                    None => {}
                }
            }
            self.report();
        }
        Ok(())
    }

    fn created(&mut self, is_root: bool) {
        if is_root {
            self.root_created = true;
        }
    }

    /// Copies a file, symbolic link or folder tree. Links are copied as links, never followed.
    /// A folder's contents are listed before its copy is made, so a copy can't copy itself.
    ///
    /// When downloading to open, no link is ever created, since a server-supplied link could point anywhere
    /// and a later download could be written through it. A linked item is downloaded as its target;
    /// links inside a downloaded folder are left out.
    fn copy_tree(&mut self, from: &Path, to: &Path, is_root: bool) -> FsResult<()> {
        self.check_cancel(from)?;
        // Checks every actual output against the Trash, including planned names and nested copies
        self.trash_protection.check_target(self.to, to)?;
        self.progress.current = Some(from.to_path_buf());
        let metadata = if self.downloading {
            None
        } else {
            let mut metadata = self.from.capture_transfer_metadata(from)?;
            if let Some(DirectoryTimes { accessed, modified }) = self.directory_times.remove(from) {
                metadata.basic.accessed = accessed.0;
                metadata.basic.modified = modified.0;
                if let Some(local) = &mut metadata.local {
                    local.accessed = accessed;
                    local.modified = modified;
                }
            }
            Some(metadata)
        };
        let result = match self.from.entry_type(from)? {
            None => Err(FsError::new(FsErrorKind::NotFound, from, "not found")),
            Some(EntryType::Symlink) if self.downloading && is_root => {
                self.copy_contents(from, to, is_root, DEFAULT_FILE_MODE)
            }
            Some(EntryType::Symlink) if self.downloading => {
                tracing::debug!("not downloading the link {}", from.display());
                self.item_done();
                Ok(())
            }
            Some(EntryType::Symlink) => {
                let target = self.from.read_link(from)?;
                self.to.create_symlink(&target, to)?;
                self.created(is_root);
                self.item_done();
                Ok(())
            }
            Some(EntryType::File) => self.copy_file(from, to, is_root),
            Some(EntryType::Dir) => {
                let children = self.from.list_dir(from)?;
                let mode = self
                    .from
                    .metadata(from)?
                    .map_or(0o700, |m| copied_mode(m.permissions));
                self.to.create_copy_dir(to, mode)?;
                self.created(is_root);
                self.item_done();
                for child in children {
                    let Some(name) = child.path.file_name() else {
                        continue;
                    };
                    self.copy_tree(&child.path, &to.join(name), false)?;
                }
                self.to.finish_copy_dir(to, mode)
            }
        };
        result?;
        if let Some(metadata) = metadata {
            self.to
                .apply_transfer_metadata(to, &metadata, self.sync_writes)?;
        }
        Ok(())
    }

    /// Copies one file in chunks, keeping its read, write and execute permissions (not set-ID or sticky; see `copied_mode`).
    fn copy_file(&mut self, from: &Path, to: &Path, is_root: bool) -> FsResult<()> {
        let mode = self
            .from
            .metadata(from)?
            .map_or(DEFAULT_FILE_MODE, |m| copied_mode(m.permissions));
        // A file downloaded to open is never made executable, as with a browser download
        let mode = if self.downloading {
            mode & !0o111
        } else {
            mode
        };
        self.copy_contents(from, to, is_root, mode)
    }

    /// Copies the contents of `from` (through a link, if it is one) to a new file `to` with permissions `mode`.
    fn copy_contents(&mut self, from: &Path, to: &Path, is_root: bool, mode: u32) -> FsResult<()> {
        let mut reader = self.from.open_reader(from)?;
        let mut writer = self.to.create_writer(to, mode)?;
        self.created(is_root);

        let mut buffer = std::mem::take(&mut self.buffer);
        buffer.resize(CHUNK_SIZE, 0);
        let result = self.copy_chunks(&mut *reader, &mut *writer, &mut buffer, from, to);
        self.buffer = buffer;
        result?;

        writer.flush().map_err(|e| FsError::from_io(e, to))?;
        if self.sync_writes || self.downloading {
            writer.sync().map_err(|e| FsError::from_io(e, to))?;
        }
        self.item_done();
        Ok(())
    }

    fn copy_chunks(
        &mut self,
        reader: &mut dyn Read,
        writer: &mut dyn Write,
        buffer: &mut [u8],
        from: &Path,
        to: &Path,
    ) -> FsResult<()> {
        loop {
            self.check_cancel(to)?;
            let count = match reader.read(buffer) {
                Ok(0) => return Ok(()),
                Ok(count) => count,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(FsError::from_io(e, from)),
            };
            writer
                .write_all(&buffer[..count])
                .map_err(|e| FsError::from_io(e, to))?;
            self.progress.bytes_done += count as u64;
            self.report();
        }
    }

    /// Copies one planned item; on failure, removes what was made of it.
    fn copy_step(&mut self, from: &Path, to: &Path) -> FsResult<()> {
        self.root_created = false;
        let result = self.copy_tree(from, to, true);
        if result.is_err() && self.root_created {
            tracing::debug!("removing the partial copy {}", to.display());
            if let Err(e) = remove_tree(self.to, to) {
                tracing::warn!("Couldn't remove the partial copy {}: {e}", to.display());
            }
        }
        result
    }

    /// Moves within one file system. Across devices, copies but keeps the source:
    /// a path-based delete could remove a replacement saved after the copy, even with a check just before.
    fn move_step(&mut self, from: &Path, to: &Path) -> FsResult<()> {
        self.check_cancel(from)?;
        let result = match self.from.rename(from, to) {
            Err(e) if e.kind == FsErrorKind::CrossDevice => {
                // Finishes and syncs the copy without deleting the source
                let syncing = std::mem::replace(&mut self.sync_writes, true);
                let copied = self.copy_step(from, to);
                self.sync_writes = syncing;
                copied?;
                Err(FsError::new(
                    FsErrorKind::SourceRetained,
                    from,
                    format!(
                        "Move incomplete: copied {} to {}. The source was kept because \
                         automatic removal across filesystems cannot safely exclude concurrent changes. \
                         Verify the destination before deciding what to do with the source",
                        from.display(),
                        to.display()
                    ),
                ))
            }
            result => result,
        };
        self.item_done();
        result
    }

    /// Deletes a file, link or folder tree, one item at a time (see `FileSystem::remove_tree`).
    fn delete_tree(&mut self, path: &Path) -> FsResult<()> {
        let fs = self.from;
        fs.remove_tree(path, &mut |step| match step {
            RemoveStep::Starting(path) => {
                self.check_cancel(path)?;
                self.progress.current = Some(path.to_path_buf());
                Ok(())
            }
            RemoveStep::Removed(_) => {
                self.item_done();
                Ok(())
            }
        })
    }
}

/// Deletes a file, symbolic link (not its target) or folder tree.
pub fn remove_tree(fs: &dyn FileSystem, path: &Path) -> FsResult<()> {
    fs.remove_tree(path, &mut |_| Ok(()))
}

/// Plans and carries out a copy, move or duplicate between file systems (or within one), continuing after a failed item.
/// Moves and duplicates stay on one file system: pass the same one twice.
pub fn run_transfer(
    from: &dyn FileSystem,
    to: &dyn FileSystem,
    sources: &[TransferSource],
    transfer: Transfer<'_>,
    cancel: &CancelFlag,
    on_progress: impl FnMut(&JobProgress),
) -> TransferReport {
    // Resolves existing source and destination folders first, since path comparison alone misses aliases and ancestor links
    if from.id() == to.id() {
        if let Transfer::CopyInto(folder) | Transfer::MoveInto(folder) = transfer {
            for source in sources {
                match from.entry_type(&source.path) {
                    Ok(Some(EntryType::Dir)) => {
                        let check = from.canonicalize(&source.path).and_then(|source_path| {
                            let destination = to.canonicalize(folder)?;
                            if destination.starts_with(&source_path) {
                                Err(FsError::new(
                                    FsErrorKind::IntoItself,
                                    &source.path,
                                    "the destination resolves inside the source folder",
                                ))
                            } else {
                                Ok(())
                            }
                        });
                        if let Err(error) = check {
                            return TransferReport::failed(error);
                        }
                    }
                    Err(error) => return TransferReport::failed(error),
                    _ => {}
                }
            }
        }
    }
    let steps = match plan_transfer(sources, transfer, |path| to.exists(path)) {
        Ok(steps) => steps,
        Err(e) => return TransferReport::failed(e),
    };
    let is_move = matches!(transfer, Transfer::MoveInto(_));
    let protection = TrashProtection::for_current_user();
    for step in &steps {
        let allowed = protection.check_target(to, &step.to).and_then(|()| {
            if is_move {
                protection.check_removal(from, &step.from)
            } else {
                Ok(())
            }
        });
        if let Err(error) = allowed {
            return TransferReport::failed(error);
        }
    }

    let mut report = TransferReport::default();
    let mut worker = Worker::new(from, to, cancel, on_progress);
    let measured = if is_move {
        worker.progress.items_total = steps.len() as u64;
        Ok(())
    } else {
        worker.measure(steps.iter().map(|step| step.from.as_path()))
    };
    if let Err(e) = measured {
        return TransferReport::stopped(e);
    }
    worker.progress.preparing = false;
    worker.report();

    for step in &steps {
        let result = if is_move {
            worker.move_step(&step.from, &step.to)
        } else {
            worker.copy_step(&step.from, &step.to)
        };
        match result {
            Ok(()) => report.created.push(step.to.clone()),
            Err(e) if e.kind == FsErrorKind::Cancelled => {
                report.cancelled = true;
                break;
            }
            Err(e) if e.kind == FsErrorKind::SourceRetained => {
                // A complete copy exists, but the move is never reported as successful
                report.created.push(step.to.clone());
                report.errors.push(e);
            }
            Err(e) => report.errors.push(e),
        }
    }
    report
}

/// Deletes items for good, continuing after a failed item.
/// Cancelling stops before the next file; already deleted items stay deleted.
pub fn run_delete(
    fs: &dyn FileSystem,
    paths: &[PathBuf],
    cancel: &CancelFlag,
    on_progress: impl FnMut(&JobProgress),
) -> TransferReport {
    let protection = TrashProtection::for_current_user();
    for path in paths {
        if let Err(error) = protection.check_removal(fs, path) {
            return TransferReport::failed(error);
        }
    }
    let mut report = TransferReport::default();
    let mut worker = Worker::new(fs, fs, cancel, on_progress);
    if let Err(e) = worker.measure(paths.iter().map(PathBuf::as_path)) {
        return TransferReport::stopped(e);
    }

    worker.progress.bytes_total = 0;
    worker.progress.preparing = false;
    worker.report();

    for path in paths {
        match worker.delete_tree(path) {
            Ok(()) => {}
            Err(e) if e.kind == FsErrorKind::Cancelled => {
                report.cancelled = true;
                break;
            }
            Err(e) => report.errors.push(e),
        }
    }
    report
}

/// Downloads one file (or folder) to `to` in the download cache `cache` (see `download_cache_path`), for opening.
/// The folders on the way are created and checked to be real folders, not links, so nothing is written outside the cache.
/// Server links are never created in the cache; an opened link is downloaded as its target.
/// Written under a temporary name and then renamed, so an older copy is replaced only by a complete one.
/// On macOS it is quarantined first (see `quarantine_download`).
pub fn run_download(
    from: &dyn FileSystem,
    path: &Path,
    cache: &Path,
    to: &Path,
    cancel: &CancelFlag,
    on_progress: impl FnMut(&JobProgress),
) -> TransferReport {
    if let Err(e) = prepare_download_folder(cache, to) {
        return TransferReport::failed(FsError::from_io(e, to.parent().unwrap_or(to)));
    }
    let partial = partial_download_path(to);
    let local = FileSystemLocal::new();
    let mut report = TransferReport::default();
    let mut worker = Worker::new(from, &local, cancel, on_progress);
    worker.downloading = true;
    if let Err(e) = worker.measure([path]) {
        return TransferReport::stopped(e);
    }
    worker.progress.preparing = false;
    worker.report();

    // Quarantines (macOS) before putting it in place, so the copy is never there unmarked
    let result = worker.copy_step(path, &partial).and_then(|()| {
        quarantine_download(&partial).map_err(|e| {
            if let Err(e) = remove_tree(&local, &partial) {
                tracing::warn!("Couldn't remove the partial download: {e}");
            }
            FsError::from_io(e, to)
        })
    });
    match result {
        Ok(()) => match replace_with(&partial, to, system_rename) {
            Ok(()) => report.created.push(to.to_path_buf()),
            Err(e) => report.errors.push(e),
        },
        Err(e) if e.kind == FsErrorKind::Cancelled => report.cancelled = true,
        Err(e) => report.errors.push(e),
    }
    report
}

/// Returns a hidden ".name.<random>.part" next to `to`, unique to one download.
fn partial_download_path(to: &Path) -> PathBuf {
    hidden_sibling(to, "part")
}

/// Returns a hidden, unique ".name.<random>.<extension>" next to `to`.
/// A long name is shortened at a character boundary to fit the 255-byte limit.
pub fn hidden_sibling(to: &Path, extension: &str) -> PathBuf {
    let name = to
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();

    let room =
        crate::services::file_ops::names::MAX_NAME_BYTES.saturating_sub(3 + 32 + extension.len());
    let name = truncate_at_char_boundary(&name, room);
    to.with_file_name(format!(
        ".{name}.{}.{extension}",
        uuid::Uuid::new_v4().simple()
    ))
}

/// Returns at most `max` bytes of `text`, cut at a character boundary.
pub fn truncate_at_char_boundary(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// What a rename does to an item already at its destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Existing {
    /// Replaces it, in one step.
    Replace,
    /// Fails, leaving it alone.
    Keep,
}

/// Renames locally: `std::fs::rename`, or a rename that never replaces.
pub fn system_rename(from: &Path, to: &Path, existing: Existing) -> std::io::Result<()> {
    match existing {
        Existing::Replace => std::fs::rename(from, to),
        Existing::Keep => rename_no_replace(from, to),
    }
}

/// Puts a finished download (`partial`) in place of any older copy at `to`, using `rename`
/// (`system_rename`; tests pass one that fails).
///
/// The older copy is never removed before the new one is in place. A file over a file or link is one atomic rename.
/// If either side is a folder, the older copy is moved aside to a hidden name and removed only once the download is in place.
/// These renames never replace anything, so anything appearing at `to` meanwhile is kept.
/// On failure the older copy is put back and the download removed; if it can't go back, the error says where it is.
pub fn replace_with(
    partial: &Path,
    to: &Path,
    mut rename: impl FnMut(&Path, &Path, Existing) -> std::io::Result<()>,
) -> FsResult<()> {
    let local = FileSystemLocal::new();
    let discard_partial = || {
        if let Err(e) = remove_tree(&local, partial) {
            tracing::warn!("Couldn't remove the partial download: {e}");
        }
    };
    let has_folder = local.entry_type(to)? == Some(EntryType::Dir)
        || local.entry_type(partial)? == Some(EntryType::Dir);
    if !has_folder || !local.exists(to)? {
        return rename(partial, to, Existing::Replace).map_err(|e| {
            discard_partial();
            FsError::from_io(e, to)
        });
    }

    let backup = hidden_sibling(to, "old");
    if let Err(e) = rename(to, &backup, Existing::Keep) {
        discard_partial();
        return Err(FsError::from_io(e, to));
    }
    if let Err(e) = rename(partial, to, Existing::Keep) {
        discard_partial();
        return match rename(&backup, to, Existing::Keep) {
            Ok(()) => Err(FsError::from_io(e, to)),
            Err(restore) => {
                tracing::error!("Couldn't put back {}: {restore}", to.display());
                Err(FsError::new(
                    FsErrorKind::Other,
                    to,
                    format!("{e}; the older copy is at {}", backup.display()),
                ))
            }
        };
    }
    if let Err(e) = remove_tree(&local, &backup) {
        tracing::warn!("Couldn't remove the older copy {}: {e}", backup.display());
    }
    Ok(())
}

/// Plans and carries out a copy, move or duplicate on one file system, immediately.
pub fn transfer(
    fs: &dyn FileSystem,
    sources: &[TransferSource],
    transfer: Transfer<'_>,
) -> TransferReport {
    run_transfer(fs, fs, sources, transfer, &CancelFlag::new(), |_| {})
}

/// Creates "Untitled folder" (or file), or the next free "Untitled folder 2", ..., in `folder`.
pub fn create_untitled(
    fs: &dyn FileSystem,
    folder: &Path,
    base: &str,
    is_dir: bool,
) -> FsResult<PathBuf> {
    let name = untitled_name(base, |name| fs.exists(&folder.join(name)).unwrap_or(true))
        .ok_or_else(|| FsError::new(FsErrorKind::AlreadyExists, folder, "no free name"))?;
    let path = folder.join(name);
    if is_dir {
        fs.create_dir(&path)?;
    } else {
        fs.create_file(&path)?;
    }
    Ok(path)
}

/// Renames an item to a typed name within its folder. Returns the new path, or `None` if unchanged.
/// Never replaces an existing item.
pub fn rename_item(fs: &dyn FileSystem, path: &Path, new_name: &str) -> FsResult<Option<PathBuf>> {
    let name = validate_file_name(new_name)
        .map_err(|e| FsError::new(FsErrorKind::InvalidName, path, e.to_string()))?;
    // A non-UTF-8 name is edited as displayed (U+FFFD for bad bytes); committing it unchanged keeps the real name
    if path.file_name().is_some_and(|old| {
        old == name || (old.to_str().is_none() && old.to_string_lossy() == new_name)
    }) {
        return Ok(None);
    }
    let parent = path
        .parent()
        .ok_or_else(|| FsError::new(FsErrorKind::InvalidName, path, "has no parent folder"))?;
    let new_path = parent.join(name);
    fs.rename(path, &new_path)?;
    Ok(Some(new_path))
}
