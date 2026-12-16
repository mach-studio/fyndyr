#![allow(dead_code)]
use fyndyr::file_systems::transfer_metadata as crate_meta;

use fyndyr::file_systems::entry::*;
use fyndyr::file_systems::metadata::*;
use fyndyr::file_systems::operations::*;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub(crate) fn write(fs: &dyn FileSystem, path: &Path, text: &str) {
    let mut writer = fs.create_writer(path, DEFAULT_FILE_MODE).unwrap();
    writer.write_all(text.as_bytes()).unwrap();
    writer.flush().unwrap();
}

pub(crate) fn read(fs: &dyn FileSystem, path: &Path) -> String {
    let mut text = String::new();
    fs.open_reader(path)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

pub(crate) fn create_file_makes_an_empty_file(fs: &dyn FileSystem, root: &Path) {
    let path = root.join("new.txt");
    fs.create_file(&path).unwrap();
    assert_eq!(fs.entry_type(&path).unwrap(), Some(EntryType::File));
    assert_eq!(read(fs, &path), "");
}

pub(crate) fn create_file_never_replaces(fs: &dyn FileSystem, root: &Path) {
    let path = root.join("notes.txt");
    write(fs, &path, "keep me");
    assert_eq!(
        fs.create_file(&path).unwrap_err().kind,
        FsErrorKind::AlreadyExists
    );
    assert_eq!(read(fs, &path), "keep me");
}

pub(crate) fn create_dir_never_replaces(fs: &dyn FileSystem, root: &Path) {
    let path = root.join("folder");
    fs.create_dir(&path).unwrap();
    fs.create_file(&path.join("inside")).unwrap();
    assert_eq!(
        fs.create_dir(&path).unwrap_err().kind,
        FsErrorKind::AlreadyExists
    );
    assert!(fs.exists(&path.join("inside")).unwrap());
}

pub(crate) fn exists_and_entry_type(fs: &dyn FileSystem, root: &Path) {
    fs.create_file(&root.join("file")).unwrap();
    fs.create_dir(&root.join("dir")).unwrap();
    assert_eq!(
        fs.entry_type(&root.join("file")).unwrap(),
        Some(EntryType::File)
    );
    assert_eq!(
        fs.entry_type(&root.join("dir")).unwrap(),
        Some(EntryType::Dir)
    );
    assert_eq!(fs.entry_type(&root.join("missing")).unwrap(), None);
    assert!(fs.exists(&root.join("file")).unwrap());
    assert!(!fs.exists(&root.join("missing")).unwrap());
}

pub(crate) fn metadata_of_missing_is_none(fs: &dyn FileSystem, root: &Path) {
    assert!(fs.metadata(&root.join("missing")).unwrap().is_none());
    fs.create_dir(&root.join("dir")).unwrap();
    let meta: PathMetadata = fs.metadata(&root.join("dir")).unwrap().unwrap();
    assert!(meta.is_dir);
}

pub(crate) fn rename_moves(fs: &dyn FileSystem, root: &Path) {
    let (from, to) = (root.join("a.txt"), root.join("b.txt"));
    write(fs, &from, "a");
    fs.rename(&from, &to).unwrap();
    assert!(!fs.exists(&from).unwrap());
    assert_eq!(read(fs, &to), "a");
}

pub(crate) fn rename_never_overwrites(fs: &dyn FileSystem, root: &Path) {
    let (a, b) = (root.join("a.txt"), root.join("b.txt"));
    write(fs, &a, "a");
    write(fs, &b, "keep me");
    assert_eq!(
        fs.rename(&a, &b).unwrap_err().kind,
        FsErrorKind::AlreadyExists
    );
    assert_eq!(read(fs, &a), "a");
    assert_eq!(read(fs, &b), "keep me");
}

pub(crate) fn rename_missing_is_not_found(fs: &dyn FileSystem, root: &Path) {
    let error = fs
        .rename(&root.join("missing"), &root.join("b"))
        .unwrap_err();
    assert_eq!(error.kind, FsErrorKind::NotFound);
}

pub(crate) fn read_preview_reads_regular_files_only(fs: &dyn FileSystem, root: &Path) {
    let path = root.join("pic.png");
    write(fs, &path, "0123456789");
    assert_eq!(
        fs.read_preview(&path, PreviewRead::Prefix(4)).unwrap(),
        b"0123"
    );
    assert_eq!(
        fs.read_preview(&path, PreviewRead::Whole(10)).unwrap(),
        b"0123456789"
    );
    // Too big to read whole: refused, not truncated
    let error = fs.read_preview(&path, PreviewRead::Whole(9)).unwrap_err();
    assert_eq!(error.kind, FsErrorKind::Unsupported);

    // Links are refused even to regular files, as are folders
    let link = root.join("link.png");
    fs.create_symlink(&path, &link).unwrap();
    let folder = root.join("folder.png");
    fs.create_dir(&folder).unwrap();
    for path in [&link, &folder] {
        for read in [PreviewRead::Prefix(4), PreviewRead::Whole(100)] {
            let error = fs.read_preview(path, read).unwrap_err();
            assert_eq!(error.kind, FsErrorKind::Unsupported, "{path:?} {read:?}");
        }
    }
    let error = fs
        .read_preview(&root.join("missing.png"), PreviewRead::Prefix(4))
        .unwrap_err();
    assert_eq!(error.kind, FsErrorKind::NotFound);
}

pub(crate) fn remove_file_and_empty_dir(fs: &dyn FileSystem, root: &Path) {
    let dir = root.join("dir");
    fs.create_dir(&dir).unwrap();
    fs.create_file(&dir.join("f")).unwrap();
    assert!(
        fs.remove_dir(&dir).is_err(),
        "a non-empty folder must not be removed"
    );
    fs.remove_file(&dir.join("f")).unwrap();
    fs.remove_dir(&dir).unwrap();
    assert!(!fs.exists(&dir).unwrap());
}

pub(crate) fn list_dir_lists_children(fs: &dyn FileSystem, root: &Path) {
    fs.create_file(&root.join("b")).unwrap();
    fs.create_dir(&root.join("a")).unwrap();
    let mut names: Vec<(String, bool)> = fs
        .list_dir(root)
        .unwrap()
        .into_iter()
        .map(|e: FileSystemEntry| (e.name().to_string(), e.is_dir()))
        .collect();
    names.sort();
    assert_eq!(names, [("a".to_string(), true), ("b".to_string(), false)]);
    assert_eq!(
        fs.list_dir(&root.join("missing")).unwrap_err().kind,
        FsErrorKind::NotFound
    );
}

pub(crate) fn symlinks_are_links(fs: &dyn FileSystem, root: &Path) {
    let target = root.join("target.txt");
    let link = root.join("link");
    write(fs, &target, "t");
    fs.create_symlink(Path::new("target.txt"), &link).unwrap();
    assert_eq!(fs.entry_type(&link).unwrap(), Some(EntryType::Symlink));
    assert_eq!(fs.read_link(&link).unwrap(), PathBuf::from("target.txt"));

    let meta = fs.metadata(&link).unwrap().unwrap();
    assert_eq!(meta.link, Some(LinkTarget::File));
    assert!(!meta.is_dir);
    // A broken link still exists, so it is never overwritten
    let broken = root.join("broken");
    fs.create_symlink(Path::new("nowhere"), &broken).unwrap();
    assert!(fs.exists(&broken).unwrap());
    let meta = fs.metadata(&broken).unwrap().unwrap();
    assert_eq!(meta.link, Some(LinkTarget::Missing));
}

pub(crate) fn links_to_folders_are_listed_as_links(fs: &dyn FileSystem, root: &Path) {
    let folder = root.join("folder");
    fs.create_dir(&folder).unwrap();
    fs.create_file(&folder.join("inside")).unwrap();
    fs.create_symlink(Path::new("folder"), &root.join("link"))
        .unwrap();
    fs.create_symlink(Path::new("nowhere"), &root.join("broken"))
        .unwrap();

    let entries = fs.list_dir(root).unwrap();
    let entry = |name: &str| entries.iter().find(|e| e.name() == name).unwrap();
    assert_eq!(entry("link").link_target(), Some(LinkTarget::Dir));
    assert!(entry("link").is_dir() && !entry("link").is_real_dir());
    assert!(entry("folder").is_real_dir() && !entry("folder").is_symlink());
    assert!(entry("broken").is_broken_link() && !entry("broken").is_dir());
    let meta = fs.metadata(&root.join("link")).unwrap().unwrap();
    assert_eq!(meta.link, Some(LinkTarget::Dir));
    assert!(!meta.is_dir);

    let names: Vec<String> = fs
        .list_dir(&root.join("link"))
        .unwrap()
        .iter()
        .map(|e| e.name().to_string())
        .collect();
    assert_eq!(names, ["inside"]);
}

pub(crate) fn missing_paths_are_not_found(fs: &dyn FileSystem, root: &Path) {
    let missing = root.join("missing");
    let kind = |result: FsResult<()>| result.unwrap_err().kind;
    assert_eq!(kind(fs.list_dir(&missing).map(drop)), FsErrorKind::NotFound);
    assert_eq!(
        kind(fs.open_reader(&missing).map(drop)),
        FsErrorKind::NotFound
    );
    assert_eq!(
        kind(fs.read_link(&missing).map(drop)),
        FsErrorKind::NotFound
    );
    assert_eq!(kind(fs.remove_file(&missing)), FsErrorKind::NotFound);
    assert_eq!(kind(fs.remove_dir(&missing)), FsErrorKind::NotFound);
    assert_eq!(fs.metadata(&missing).unwrap().map(|m| m.size), None);
    assert_eq!(fs.entry_type(&missing).unwrap(), None);
}

pub(crate) fn unreadable_file_is_permission_denied(fs: &dyn FileSystem, root: &Path) {
    let path = root.join("secret.txt");
    let writer = fs.create_writer(&path, 0o000).unwrap();
    drop(writer);
    match fs.open_reader(&path).map(drop) {
        Err(error) => assert_eq!(error.kind, FsErrorKind::PermissionDenied),
        // Root reads anything
        Ok(_) => eprintln!("permissions aren't enforced for this user: skipped"),
    }
}

pub(crate) fn reader_and_writer_round_trip(fs: &dyn FileSystem, root: &Path) {
    let path = root.join("data.bin");
    let bytes: Vec<u8> = (0..=255).cycle().take(100_000).collect();
    let mut writer = fs.create_writer(&path, 0o600).unwrap();
    writer.write_all(&bytes).unwrap();
    writer.flush().unwrap();
    drop(writer);

    let mut read_back = Vec::new();
    fs.open_reader(&path)
        .unwrap()
        .read_to_end(&mut read_back)
        .unwrap();
    assert_eq!(read_back, bytes);
    let meta = fs.metadata(&path).unwrap().unwrap();
    assert_eq!(meta.permissions & 0o777, 0o600);
}

pub(crate) fn create_writer_never_replaces(fs: &dyn FileSystem, root: &Path) {
    let path = root.join("notes.txt");
    write(fs, &path, "keep me");
    let error = fs.create_writer(&path, DEFAULT_FILE_MODE).err().unwrap();
    assert_eq!(error.kind, FsErrorKind::AlreadyExists);
    assert_eq!(read(fs, &path), "keep me");
}

/// Runs every case, each with a fresh folder from `fresh_root`.
pub(crate) type Case = fn(&dyn FileSystem, &Path);

pub(crate) const CASES: &[(&str, Case)] = &[
    (
        "create_file_makes_an_empty_file",
        create_file_makes_an_empty_file,
    ),
    ("create_file_never_replaces", create_file_never_replaces),
    ("create_dir_never_replaces", create_dir_never_replaces),
    ("exists_and_entry_type", exists_and_entry_type),
    ("metadata_of_missing_is_none", metadata_of_missing_is_none),
    ("rename_moves", rename_moves),
    ("rename_never_overwrites", rename_never_overwrites),
    ("rename_missing_is_not_found", rename_missing_is_not_found),
    (
        "read_preview_reads_regular_files_only",
        read_preview_reads_regular_files_only,
    ),
    ("remove_file_and_empty_dir", remove_file_and_empty_dir),
    ("list_dir_lists_children", list_dir_lists_children),
    ("symlinks_are_links", symlinks_are_links),
    ("reader_and_writer_round_trip", reader_and_writer_round_trip),
    ("create_writer_never_replaces", create_writer_never_replaces),
    (
        "links_to_folders_are_listed_as_links",
        links_to_folders_are_listed_as_links,
    ),
    ("missing_paths_are_not_found", missing_paths_are_not_found),
    (
        "unreadable_file_is_permission_denied",
        unreadable_file_is_permission_denied,
    ),
];

/// Delegates to `inner`, with injectable faults:
/// - `rename` reports a cross-device move when `cross_device_rename` is set
/// - reading a file named in `fail_copies` is refused
/// - writing fails once `fail_after_bytes` bytes went into one file
/// - with `remote_id` it reports a remote file system
/// - it never has a trash, so tests can't fill the real one
pub(crate) struct FaultyFs<F: FileSystem> {
    pub(crate) inner: F,
    pub(crate) cross_device_rename: bool,
    pub(crate) fail_metadata: bool,
    pub(crate) fail_copies: Vec<&'static str>,
    pub(crate) fail_after_bytes: Option<u64>,
    pub(crate) remote_id: Option<Uuid>,
}

impl FaultyFs<fyndyr::file_systems::local::FileSystemLocal> {
    /// Returns the local file system, failing nothing yet.
    pub(crate) fn local() -> Self {
        Self {
            inner: fyndyr::file_systems::local::FileSystemLocal::new(),
            cross_device_rename: false,
            fail_metadata: false,
            fail_copies: Vec::new(),
            fail_after_bytes: None,
            remote_id: None,
        }
    }

    /// Returns local files acting as "another host": no trash, a remote id.
    pub(crate) fn remote() -> Self {
        Self {
            remote_id: Some(Uuid::new_v4()),
            ..Self::local()
        }
    }
}

/// Fails a write once the limit is passed.
struct FailingWriter {
    inner: Box<dyn FileWriter>,
    remaining: u64,
}

impl FileWriter for FailingWriter {
    fn sync(&mut self) -> io::Result<()> {
        self.inner.sync()
    }
}

impl Write for FailingWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.len() as u64 > self.remaining {
            return Err(io::Error::other("injected write failure"));
        }
        self.remaining -= buf.len() as u64;
        self.inner.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl<F: FileSystem> FileSystem for FaultyFs<F> {
    fn id(&self) -> FileSystemId {
        match self.remote_id {
            Some(id) => FileSystemId::Remote(id),
            None => self.inner.id(),
        }
    }
    fn list_dir(&self, path: &Path) -> FsResult<Vec<FileSystemEntry>> {
        self.inner.list_dir(path)
    }
    fn metadata(&self, path: &Path) -> FsResult<Option<PathMetadata>> {
        self.inner.metadata(path)
    }
    fn capture_transfer_metadata(&self, path: &Path) -> FsResult<crate_meta::TransferMetadata> {
        self.inner.capture_transfer_metadata(path)
    }

    fn apply_transfer_metadata(
        &self,
        path: &Path,
        metadata: &crate_meta::TransferMetadata,
        strict: bool,
    ) -> FsResult<()> {
        if self.fail_metadata {
            return Err(FsError::new(
                FsErrorKind::PermissionDenied,
                path,
                "injected metadata failure",
            ));
        }
        self.inner.apply_transfer_metadata(path, metadata, strict)
    }

    fn entry_type(&self, path: &Path) -> FsResult<Option<EntryType>> {
        self.inner.entry_type(path)
    }
    fn canonicalize(&self, path: &Path) -> FsResult<PathBuf> {
        self.inner.canonicalize(path)
    }

    fn create_file(&self, path: &Path) -> FsResult<()> {
        self.inner.create_file(path)
    }
    fn create_dir(&self, path: &Path) -> FsResult<()> {
        self.inner.create_dir(path)
    }
    fn create_copy_dir(&self, path: &Path, mode: u32) -> FsResult<()> {
        self.inner.create_copy_dir(path, mode)
    }
    fn finish_copy_dir(&self, path: &Path, mode: u32) -> FsResult<()> {
        self.inner.finish_copy_dir(path, mode)
    }
    fn rename(&self, from: &Path, to: &Path) -> FsResult<()> {
        if self.cross_device_rename {
            return Err(FsError::new(FsErrorKind::CrossDevice, to, "cross-device"));
        }
        self.inner.rename(from, to)
    }
    fn open_reader(&self, path: &Path) -> FsResult<Box<dyn Read + Send>> {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if self.fail_copies.contains(&name) {
            return Err(FsError::new(
                FsErrorKind::PermissionDenied,
                path,
                "injected",
            ));
        }
        self.inner.open_reader(path)
    }
    fn create_writer(&self, path: &Path, mode: u32) -> FsResult<Box<dyn FileWriter>> {
        let writer = self.inner.create_writer(path, mode)?;
        Ok(match self.fail_after_bytes {
            Some(limit) => Box::new(FailingWriter {
                inner: writer,
                remaining: limit,
            }),
            None => writer,
        })
    }
    fn read_link(&self, path: &Path) -> FsResult<PathBuf> {
        self.inner.read_link(path)
    }
    fn create_symlink(&self, target: &Path, link: &Path) -> FsResult<()> {
        self.inner.create_symlink(target, link)
    }
    fn remove_file(&self, path: &Path) -> FsResult<()> {
        self.inner.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> FsResult<()> {
        self.inner.remove_dir(path)
    }
    fn read_preview(&self, path: &Path, read: PreviewRead) -> FsResult<Vec<u8>> {
        self.inner.read_preview(path, read)
    }
}

/// Runs only one task's outputs, without follow-up listing or widget effects.
pub(crate) fn finish_task(
    model: &mut fyndyr::app::model::Fyndyr,
    task: iced::Task<fyndyr::app::message::Message>,
) {
    use futures::StreamExt;
    if let Some(mut stream) = iced_runtime::task::into_stream(task) {
        futures::executor::block_on(async {
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(message) = action {
                    let _ = fyndyr::app::update::update(model, message);
                }
            }
        });
    }
}
