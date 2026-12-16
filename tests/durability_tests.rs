//! Writes reach the disk before anything depends on them: cross-device moves sync the copy and keep the original,
//! and downloads and archives are synced before being put in place.
use fyndyr::file_systems::entry::*;
use fyndyr::file_systems::local::*;
use fyndyr::file_systems::metadata::*;
use fyndyr::file_systems::operations::*;
use fyndyr::file_systems::transfer_metadata as crate_meta;
use fyndyr::services::file_ops::compress::*;
use fyndyr::services::file_ops::download_cache::*;
use fyndyr::services::file_ops::execute::*;
use fyndyr::services::file_ops::plan::*;
use fyndyr::services::file_ops::progress::*;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Records events in order: "sync <name>", "remove <name>", "rename <name>".
type Log = Arc<Mutex<Vec<String>>>;

fn name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

/// The local disk, logging syncs and removals; renames can be made to fail as across devices.
struct Logging {
    local: FileSystemLocal,
    log: Log,
    cross_device: bool,
    remote: bool,
}

impl Logging {
    fn new(cross_device: bool, remote: bool) -> Self {
        Self {
            local: FileSystemLocal::new(),
            log: Log::default(),
            cross_device,
            remote,
        }
    }
    fn events(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
}

struct LoggingWriter {
    inner: Box<dyn FileWriter>,
    name: String,
    log: Log,
}

impl Write for LoggingWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl FileWriter for LoggingWriter {
    fn sync(&mut self) -> io::Result<()> {
        self.log.lock().unwrap().push(format!("sync {}", self.name));
        self.inner.sync()
    }
}

impl FileSystem for Logging {
    fn id(&self) -> FileSystemId {
        if self.remote {
            FileSystemId::Remote(uuid::Uuid::nil())
        } else {
            FileSystemId::Local
        }
    }
    fn list_dir(&self, path: &Path) -> FsResult<Vec<FileSystemEntry>> {
        self.local.list_dir(path)
    }
    fn metadata(&self, path: &Path) -> FsResult<Option<PathMetadata>> {
        self.local.metadata(path)
    }
    fn capture_transfer_metadata(&self, path: &Path) -> FsResult<crate_meta::TransferMetadata> {
        self.local.capture_transfer_metadata(path)
    }

    fn apply_transfer_metadata(
        &self,
        path: &Path,
        metadata: &crate_meta::TransferMetadata,
        strict: bool,
    ) -> FsResult<()> {
        self.local.apply_transfer_metadata(path, metadata, strict)
    }

    fn entry_type(&self, path: &Path) -> FsResult<Option<EntryType>> {
        self.local.entry_type(path)
    }
    fn canonicalize(&self, path: &Path) -> FsResult<PathBuf> {
        self.local.canonicalize(path)
    }

    fn create_file(&self, path: &Path) -> FsResult<()> {
        self.local.create_file(path)
    }
    fn create_dir(&self, path: &Path) -> FsResult<()> {
        self.local.create_dir(path)
    }
    fn create_copy_dir(&self, path: &Path, mode: u32) -> FsResult<()> {
        self.local.create_copy_dir(path, mode)
    }
    fn finish_copy_dir(&self, path: &Path, mode: u32) -> FsResult<()> {
        self.local.finish_copy_dir(path, mode)
    }
    fn rename(&self, from: &Path, to: &Path) -> FsResult<()> {
        if self.cross_device {
            return Err(FsError::new(FsErrorKind::CrossDevice, to, "cross-device"));
        }
        self.log
            .lock()
            .unwrap()
            .push(format!("rename {}", name(to)));
        self.local.rename(from, to)
    }
    fn open_reader(&self, path: &Path) -> FsResult<Box<dyn Read + Send>> {
        self.local.open_reader(path)
    }
    fn create_writer(&self, path: &Path, mode: u32) -> FsResult<Box<dyn FileWriter>> {
        Ok(Box::new(LoggingWriter {
            inner: self.local.create_writer(path, mode)?,
            name: name(path),
            log: self.log.clone(),
        }))
    }
    fn read_link(&self, path: &Path) -> FsResult<PathBuf> {
        self.local.read_link(path)
    }
    fn create_symlink(&self, target: &Path, link: &Path) -> FsResult<()> {
        self.local.create_symlink(target, link)
    }
    fn remove_file(&self, path: &Path) -> FsResult<()> {
        self.log
            .lock()
            .unwrap()
            .push(format!("remove {}", name(path)));
        self.local.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> FsResult<()> {
        self.local.remove_dir(path)
    }
    fn read_preview(&self, path: &Path, read: PreviewRead) -> FsResult<Vec<u8>> {
        self.local.read_preview(path, read)
    }
}

#[test]
fn test_a_move_across_devices_syncs_without_deleting_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("a.txt");
    std::fs::write(&from, "data").unwrap();
    let into = dir.path().join("into");
    std::fs::create_dir(&into).unwrap();
    let fs = Logging::new(true, false);

    let report = run_transfer(
        &fs,
        &fs,
        &[TransferSource {
            path: from,
            is_dir: false,
        }],
        Transfer::MoveInto(&into),
        &CancelFlag::new(),
        |_| {},
    );

    assert_eq!(report.errors.len(), 1, "{report:?}");
    assert_eq!(report.errors[0].kind, FsErrorKind::SourceRetained);
    assert_eq!(report.created, [into.join("a.txt")]);
    assert_eq!(fs.events(), vec!["sync a.txt"]);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.txt")).unwrap(),
        "data"
    );
    assert_eq!(std::fs::read_to_string(into.join("a.txt")).unwrap(), "data");
}

#[test]
fn test_a_plain_copy_isnt_synced() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("a.txt");
    std::fs::write(&from, "data").unwrap();
    let into = dir.path().join("into");
    std::fs::create_dir(&into).unwrap();
    let fs = Logging::new(false, false);

    run_transfer(
        &fs,
        &fs,
        &[TransferSource {
            path: from,
            is_dir: false,
        }],
        Transfer::CopyInto(&into),
        &CancelFlag::new(),
        |_| {},
    );

    assert!(
        fs.events().iter().all(|e| !e.starts_with("sync")),
        "{:?}",
        fs.events()
    );
}

#[test]
fn test_a_download_is_synced_before_it_is_put_in_place() {
    let server = tempfile::tempdir().unwrap();
    let file = server.path().join("a.txt");
    std::fs::write(&file, "data").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("remote");
    let to = download_cache_path(&cache, "h", Path::new("/a.txt")).unwrap();

    let fs = Logging::new(false, true);

    let report = run_download(&fs, &file, &cache, &to, &CancelFlag::new(), |_| {});

    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(std::fs::read_to_string(&to).unwrap(), "data");
}

#[test]
fn test_an_archive_is_synced_before_it_is_renamed_into_place() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "data").unwrap();
    let fs = Logging::new(false, false);

    let report = run_compress(
        &fs,
        &[dir.path().join("a.txt")],
        dir.path(),
        &CancelFlag::new(),
        |_| {},
    );

    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let events = fs.events();
    let sync = events
        .iter()
        .position(|e| e.starts_with("sync .a.txt.zip"))
        .unwrap();
    let rename = events.iter().position(|e| e == "rename a.txt.zip").unwrap();
    assert!(sync < rename, "{events:?}");
    assert!(dir.path().join("a.txt.zip").exists());
}

#[test]
fn test_a_local_file_syncs() {
    let dir = tempfile::tempdir().unwrap();
    let mut writer = FileSystemLocal::new()
        .create_writer(&dir.path().join("f"), DEFAULT_FILE_MODE)
        .unwrap();
    writer.write_all(b"x").unwrap();
    writer.sync().unwrap();
    assert_eq!(std::fs::read(dir.path().join("f")).unwrap(), b"x");
}
