use crate::file_systems::operations::{
    EntryType, FileSystem, FileWriter, FsError, FsErrorKind, FsResult, DEFAULT_FILE_MODE,
};
use crate::services::file_ops::execute::TransferReport;
use crate::services::file_ops::names::{available_name, MAX_NAME_ATTEMPTS, MAX_NAME_BYTES};
use crate::services::file_ops::progress::{CancelFlag, JobProgress};
use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::io::{BufWriter, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

/// What several items are compressed into.
pub const ARCHIVE_BASE_NAME: &str = "Archive";

/// How much of a file is read between progress reports and cancel checks.
const CHUNK_SIZE: usize = 256 * 1024;

/// Files this big or bigger get ZIP64 sizes up front: deflating can grow data slightly,
/// and a streamed entry can't switch to ZIP64 afterwards.
const ZIP64_FILE_THRESHOLD: u64 = 0xFFFF_0000;

const LOCAL_HEADER_SIGNATURE: u32 = 0x0403_4b50;
const DATA_DESCRIPTOR_SIGNATURE: u32 = 0x0807_4b50;
const CENTRAL_HEADER_SIGNATURE: u32 = 0x0201_4b50;
const ZIP64_END_SIGNATURE: u32 = 0x0606_4b50;
const ZIP64_LOCATOR_SIGNATURE: u32 = 0x0706_4b50;
const END_SIGNATURE: u32 = 0x0605_4b50;

/// Sizes and checksum follow the data (general purpose flag bit 3).
const FLAG_DATA_DESCRIPTOR: u16 = 1 << 3;
/// The name is UTF-8 (general purpose flag bit 11).
const FLAG_UTF8: u16 = 1 << 11;

const METHOD_STORED: u16 = 0;
const METHOD_DEFLATED: u16 = 8;

/// Made on Unix (high byte 3), by version 6.3 of the format.
const VERSION_MADE_BY: u16 = (3 << 8) | 63;
const VERSION_DEFLATE: u16 = 20;
const VERSION_ZIP64: u16 = 45;

const S_IFDIR: u32 = 0o040000;
const S_IFREG: u32 = 0o100000;
const S_IFLNK: u32 = 0o120000;
/// The MS-DOS folder attribute, for readers that check only that.
const DOS_DIRECTORY: u32 = 0x10;

const EXTRA_ZIP64: u16 = 0x0001;
/// Info-ZIP extended timestamp: the modification time in Unix seconds.
const EXTRA_TIMESTAMP: u16 = 0x5455;

/// Returns the archive's name for `sources`: "name.zip" for one item (keeping the full name, as Finder does),
/// "Archive.zip" for several, then "name 2.zip", ... until one isn't `taken`.
pub fn archive_name(
    sources: &[PathBuf],
    mut taken: impl FnMut(&OsStr) -> bool,
) -> Option<OsString> {
    let base = match sources {
        [one] => one.file_name()?.to_os_string(),
        _ => OsString::from(ARCHIVE_BASE_NAME),
    };
    (1..=MAX_NAME_ATTEMPTS)
        .map(|n| {
            let mut name = base.clone();
            if n > 1 {
                name.push(format!(" {n}"));
            }
            name.push(".zip");
            name
        })
        .filter(|name| name.len() <= MAX_NAME_BYTES)
        .find(|name| !taken(name))
}

/// Returns where the archive goes: the items' shared folder, or `fallback` if they come from several folders.
pub fn archive_folder(sources: &[PathBuf], fallback: &Path) -> PathBuf {
    let mut parents = sources.iter().map(|path| path.parent());
    match parents.next().flatten() {
        Some(first) if parents.all(|parent| parent == Some(first)) => first.to_path_buf(),
        _ => fallback.to_path_buf(),
    }
}

/// Returns the items to archive, in path order, leaving out repeats and items inside another chosen folder.
pub fn top_level_sources(sources: &[PathBuf]) -> Vec<PathBuf> {
    let mut sorted: Vec<PathBuf> = sources.to_vec();
    sorted.sort();
    sorted.dedup();
    let mut kept: Vec<PathBuf> = Vec::new();
    for path in sorted {
        if !kept.iter().any(|folder| path.starts_with(folder)) {
            kept.push(path);
        }
    }
    kept
}

/// Compresses `sources` (on `fs`) into a new archive in `folder` (see `archive_name`), storing its path in `created`.
/// Any unreadable item fails the whole archive, as in Finder, leaving nothing behind.
pub fn run_compress(
    fs: &dyn FileSystem,
    sources: &[PathBuf],
    folder: &Path,
    cancel: &CancelFlag,
    on_progress: impl FnMut(&JobProgress),
) -> TransferReport {
    let sources = top_level_sources(sources);
    if sources.is_empty() {
        return TransferReport::default();
    }
    let partial = hidden_partial(folder, &sources);
    let mut compressor = Compressor {
        fs,
        cancel,
        on_progress,
        progress: JobProgress {
            preparing: true,
            ..Default::default()
        },
        skip: partial.clone(),
        output: folder.to_path_buf(),
    };
    let entries = match compressor.measure(&sources) {
        Ok(entries) => entries,
        Err(e) => return TransferReport::stopped(e),
    };
    compressor.progress.preparing = false;
    compressor.report();

    let written = fs
        .create_writer(&partial, DEFAULT_FILE_MODE)
        .and_then(|writer| {
            let mut zip = ZipWriter::new(BufWriter::with_capacity(CHUNK_SIZE, writer));

            let result = match compressor.write_all(&mut zip, &entries) {
                // Syncs before renaming into place
                Ok(()) => zip
                    .finish()
                    .and_then(|out| out.into_inner().map_err(|e| e.into_error()))
                    .and_then(|mut out| out.sync())
                    .map_err(|e| FsError::from_io(e, folder)),
                Err(e) => {
                    drop(zip);
                    Err(e)
                }
            };
            if result.is_err() {
                if let Err(e) = fs.remove_file(&partial) {
                    tracing::warn!("Couldn't remove the partial archive: {e}");
                }
            }
            result
        });
    if let Err(e) = written {
        return TransferReport::stopped(e);
    }

    match put_in_place(fs, &partial, folder, &sources) {
        Ok(archive) => TransferReport {
            created: vec![archive],
            ..Default::default()
        },
        Err(e) => {
            if let Err(e) = fs.remove_file(&partial) {
                tracing::warn!("Couldn't remove the partial archive: {e}");
            }
            TransferReport::failed(e)
        }
    }
}

/// Returns a hidden temporary name ".Archive.zip.<random>.part" in `folder`, unique to one job.
fn hidden_partial(folder: &Path, sources: &[PathBuf]) -> PathBuf {
    let base = match sources {
        [one] => one
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        _ => ARCHIVE_BASE_NAME.to_string(),
    };

    let mut base = base;
    while base.len() > 150 {
        base.pop();
    }
    folder.join(format!(
        ".{base}.zip.{}.part",
        uuid::Uuid::new_v4().simple()
    ))
}

/// Renames the finished archive to the first free name, never replacing anything.
fn put_in_place(
    fs: &dyn FileSystem,
    partial: &Path,
    folder: &Path,
    sources: &[PathBuf],
) -> FsResult<PathBuf> {
    let mut refused: HashSet<OsString> = HashSet::new();
    loop {
        let name = archive_name(sources, |name| {
            refused.contains(name) || fs.exists(&folder.join(name)).unwrap_or(true)
        })
        .ok_or_else(|| FsError::new(FsErrorKind::AlreadyExists, folder, "no free name"))?;
        let archive = folder.join(&name);
        match fs.rename(partial, &archive) {
            Ok(()) => return Ok(archive),
            Err(e) if e.kind == FsErrorKind::AlreadyExists && refused.len() < 100 => {
                refused.insert(name);
            }
            Err(e) => return Err(e),
        }
    }
}

/// One item to put in the archive.
#[derive(Clone, Debug)]
struct Item {
    path: PathBuf,
    /// Its name in the archive ("folder/sub/file"; a folder ends in "/").
    name: Vec<u8>,
    utf8: bool,
    kind: EntryType,
    /// Read, write and execute bits.
    mode: u32,
    modified: i64,
    /// Expected size, for files.
    size: u64,
}

struct Compressor<'a, F: FnMut(&JobProgress)> {
    fs: &'a dyn FileSystem,
    cancel: &'a CancelFlag,
    on_progress: F,
    progress: JobProgress,
    /// The archive being written, which is never added to itself.
    skip: PathBuf,
    /// Where the archive goes, named in errors writing it.
    output: PathBuf,
}

impl<F: FnMut(&JobProgress)> Compressor<'_, F> {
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

    /// Collects everything to archive, folders before their contents, each folder's items in name order.
    /// Links are listed, never followed. Clashing top-level names get " 2", " 3", ...
    fn measure(&mut self, sources: &[PathBuf]) -> FsResult<Vec<Item>> {
        let mut items = Vec::new();
        let mut top_names: HashSet<OsString> = HashSet::new();
        for source in sources {
            self.check_cancel(source)?;
            let original = source.file_name().ok_or_else(|| {
                FsError::new(FsErrorKind::InvalidName, source, "has no file name")
            })?;
            let kind = self
                .fs
                .entry_type(source)?
                .ok_or_else(|| FsError::new(FsErrorKind::NotFound, source, "not found"))?;
            let name = available_name(original, kind == EntryType::Dir, |candidate| {
                top_names.contains(candidate)
            })
            .ok_or_else(|| FsError::new(FsErrorKind::AlreadyExists, source, "no free name"))?;
            top_names.insert(name.clone());
            self.add(source, &[name], kind, &mut items)?;
        }
        Ok(items)
    }

    fn add(
        &mut self,
        path: &Path,
        names: &[OsString],
        kind: EntryType,
        items: &mut Vec<Item>,
    ) -> FsResult<()> {
        self.check_cancel(path)?;
        if path == self.skip {
            return Ok(());
        }
        let metadata = self.fs.metadata(path)?.unwrap_or_default();
        // Only regular files are read; a named pipe or device would block or never end, so it is left out
        let file_type = metadata.permissions & 0o170000;
        if kind == EntryType::File && file_type != 0 && file_type != S_IFREG {
            tracing::debug!("not compressing the special file {}", path.display());
            return Ok(());
        }
        let (name, utf8) = archive_entry_name(names, kind == EntryType::Dir);
        // A ZIP entry name is at most 65,535 bytes; a longer one fails the job rather than being cut
        check_entry_name(&name).map_err(|e| FsError::from_io(e, path))?;
        self.progress.items_total += 1;
        if kind == EntryType::File {
            self.progress.bytes_total += metadata.size;
        }
        items.push(Item {
            path: path.to_path_buf(),
            name,
            utf8,
            kind,
            mode: if kind == EntryType::Symlink {
                0o777
            } else {
                metadata.permissions & 0o777
            },
            modified: metadata.modified,
            size: metadata.size,
        });
        if kind == EntryType::Dir {
            self.report();
            let mut children = self.fs.list_dir(path)?;
            children.sort_by(|a, b| a.path.cmp(&b.path));
            for child in children {
                let Some(child_name) = child.path.file_name() else {
                    continue;
                };
                let child_kind = match &child.metadata {
                    _ if child.is_symlink() => EntryType::Symlink,
                    Some(metadata) if metadata.is_dir => EntryType::Dir,
                    Some(_) => EntryType::File,
                    None => match self.fs.entry_type(&child.path)? {
                        Some(kind) => kind,
                        None => continue,
                    },
                };
                let mut child_names = names.to_vec();
                child_names.push(child_name.to_os_string());
                self.add(&child.path, &child_names, child_kind, items)?;
            }
        }
        Ok(())
    }

    fn write_all<W: Write>(&mut self, zip: &mut ZipWriter<W>, items: &[Item]) -> FsResult<()> {
        let mut buffer = vec![0; CHUNK_SIZE];
        for item in items {
            self.check_cancel(&item.path)?;
            self.progress.current = Some(item.path.clone());
            match item.kind {
                EntryType::Dir => zip
                    .add_stored(item, S_IFDIR, &[])
                    .map_err(|e| FsError::from_io(e, &item.path))?,
                EntryType::Symlink => {
                    let target = self.fs.read_link(&item.path)?;
                    zip.add_stored(item, S_IFLNK, target.as_os_str().as_encoded_bytes())
                        .map_err(|e| FsError::from_io(e, &item.path))?
                }
                EntryType::File => self.write_file(zip, item, &mut buffer)?,
            }
            self.progress.items_done += 1;
            self.report();
        }
        Ok(())
    }

    fn write_file<W: Write>(
        &mut self,
        zip: &mut ZipWriter<W>,
        item: &Item,
        buffer: &mut [u8],
    ) -> FsResult<()> {
        // Checks it is still a file, not swapped for a folder or link since listing
        if self.fs.entry_type(&item.path)? != Some(EntryType::File) {
            return Err(FsError::new(
                FsErrorKind::Unsupported,
                &item.path,
                "changed while compressing",
            ));
        }
        let mut reader = self.fs.open_reader(&item.path)?;
        let zip64 = item.size >= ZIP64_FILE_THRESHOLD;
        let mut entry = zip
            .start_deflated(item, zip64)
            .map_err(|e| FsError::from_io(e, &item.path))?;
        loop {
            self.check_cancel(&item.path)?;
            let count = match reader.read(buffer) {
                Ok(0) => break,
                Ok(count) => count,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(FsError::from_io(e, &item.path)),
            };
            zip.write_deflated(&mut entry, &buffer[..count])
                .map_err(|e| FsError::from_io(e, &self.output))?;
            self.progress.bytes_done += count as u64;
            self.report();
        }
        zip.finish_deflated(entry).map_err(|e| {
            let path = if e.kind() == ErrorKind::Other {
                &item.path
            } else {
                &self.output
            };
            FsError::from_io(e, path)
        })
    }
}

/// The longest ZIP entry name, in bytes (a 16-bit length).
pub const MAX_ENTRY_NAME_BYTES: usize = u16::MAX as usize;

/// Fails with `InvalidInput` if a name is too long for a ZIP entry.
pub fn check_entry_name(name: &[u8]) -> std::io::Result<()> {
    if name.len() > MAX_ENTRY_NAME_BYTES {
        return Err(std::io::Error::new(
            ErrorKind::InvalidInput,
            format!(
                "its path in the archive is {} bytes; ZIP allows {MAX_ENTRY_NAME_BYTES}",
                name.len()
            ),
        ));
    }
    Ok(())
}

/// Returns a header's 16-bit length field, or an error if it doesn't fit.
fn len16(len: usize) -> std::io::Result<u16> {
    u16::try_from(len)
        .map_err(|_| std::io::Error::new(ErrorKind::InvalidInput, "too long for a ZIP header"))
}

/// Returns the entry name from its parts, "a/b/c", or "a/b/" for a folder.
/// UTF-8 if every part is (and flagged so); otherwise the bytes as on disk.
pub fn archive_entry_name(names: &[OsString], is_dir: bool) -> (Vec<u8>, bool) {
    let mut name = Vec::new();
    for (index, part) in names.iter().enumerate() {
        if index > 0 {
            name.push(b'/');
        }
        name.extend_from_slice(part.as_encoded_bytes());
    }
    if is_dir {
        name.push(b'/');
    }
    let utf8 = std::str::from_utf8(&name).is_ok();
    (name, utf8)
}

/// Converts Unix seconds to an MS-DOS date and time (local time, two-second steps, clamped to 1980–2107).
fn dos_date_time(timestamp: i64) -> (u16, u16) {
    use chrono::{Datelike, Local, TimeZone, Timelike};
    let Some(time) = Local.timestamp_opt(timestamp, 0).earliest() else {
        return (0, (1 << 5) | 1);
    };
    if time.year() < 1980 {
        return (0, (1 << 5) | 1);
    }
    if time.year() > 2107 {
        return ((23 << 11) | (59 << 5) | 29, (127 << 9) | (12 << 5) | 31);
    }
    let dos_time =
        ((time.hour() as u16) << 11) | ((time.minute() as u16) << 5) | (time.second() as u16 / 2);
    let dos_date =
        (((time.year() - 1980) as u16) << 9) | ((time.month() as u16) << 5) | (time.day() as u16);
    (dos_time, dos_date)
}

/// Bytes written so far, for offsets and compressed sizes.
struct Counting<W: Write> {
    inner: W,
    written: u64,
}

impl<W: Write> Write for Counting<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let count = self.inner.write(buf)?;
        self.written += count as u64;
        Ok(count)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// A central directory record, written at the end.
struct CentralRecord {
    name: Vec<u8>,
    flags: u16,
    method: u16,
    dos_time: u16,
    dos_date: u16,
    crc: u32,
    compressed: u64,
    uncompressed: u64,
    offset: u64,
    external: u32,
    modified: i64,
    zip64_local: bool,
}

/// A file being deflated into the archive.
struct DeflatedEntry {
    record: CentralRecord,
    encoder: DeflateEncoder<Vec<u8>>,
    crc: Crc,
    /// Bytes read (`Crc::amount` is only 32 bits).
    read: u64,
    start: u64,
}

/// A zip archive written front to back, never seeking.
struct ZipWriter<W: Write> {
    out: Counting<W>,
    records: Vec<CentralRecord>,
}

fn put16(bytes: &mut Vec<u8>, value: u16) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn put32(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn put64(bytes: &mut Vec<u8>, value: u64) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

/// Returns a size or offset for a 32-bit field: 0xFFFFFFFF if ZIP64 holds it.
fn clamp32(value: u64) -> u32 {
    if value >= u32::MAX as u64 {
        u32::MAX
    } else {
        value as u32
    }
}

fn timestamp_extra(modified: i64) -> Vec<u8> {
    let mut extra = Vec::new();
    put16(&mut extra, EXTRA_TIMESTAMP);
    put16(&mut extra, 5);

    extra.push(1);
    put32(&mut extra, modified.clamp(0, u32::MAX as i64) as u32);
    extra
}

impl<W: Write> ZipWriter<W> {
    fn new(inner: W) -> Self {
        Self {
            out: Counting { inner, written: 0 },
            records: Vec::new(),
        }
    }

    fn record(&self, item: &Item, file_type: u32, method: u16, flags: u16) -> CentralRecord {
        let (dos_time, dos_date) = dos_date_time(item.modified);
        let mut external = (file_type | item.mode) << 16;
        if file_type == S_IFDIR {
            external |= DOS_DIRECTORY;
        }
        CentralRecord {
            name: item.name.clone(),
            flags: flags | if item.utf8 { FLAG_UTF8 } else { 0 },
            method,
            dos_time,
            dos_date,
            crc: 0,
            compressed: 0,
            uncompressed: 0,
            offset: self.out.written,
            external,
            modified: item.modified,
            zip64_local: false,
        }
    }

    fn write_local_header(&mut self, record: &CentralRecord) -> std::io::Result<()> {
        let mut extra = timestamp_extra(record.modified);
        if record.zip64_local {
            put16(&mut extra, EXTRA_ZIP64);
            put16(&mut extra, 16);
            put64(&mut extra, record.uncompressed);
            put64(&mut extra, record.compressed);
        }
        let (compressed, uncompressed) = if record.zip64_local {
            (u32::MAX, u32::MAX)
        } else {
            (record.compressed as u32, record.uncompressed as u32)
        };
        let mut header = Vec::with_capacity(30 + record.name.len() + extra.len());
        put32(&mut header, LOCAL_HEADER_SIGNATURE);
        put16(
            &mut header,
            if record.zip64_local {
                VERSION_ZIP64
            } else {
                VERSION_DEFLATE
            },
        );
        put16(&mut header, record.flags);
        put16(&mut header, record.method);
        put16(&mut header, record.dos_time);
        put16(&mut header, record.dos_date);
        put32(&mut header, record.crc);
        put32(&mut header, compressed);
        put32(&mut header, uncompressed);
        put16(&mut header, len16(record.name.len())?);
        put16(&mut header, len16(extra.len())?);
        header.extend_from_slice(&record.name);
        header.extend_from_slice(&extra);
        self.out.write_all(&header)
    }

    /// Writes a folder, link or other entry whose data is known up front.
    fn add_stored(&mut self, item: &Item, file_type: u32, data: &[u8]) -> std::io::Result<()> {
        let mut record = self.record(item, file_type, METHOD_STORED, 0);
        let mut crc = Crc::new();
        crc.update(data);
        record.crc = crc.sum();
        record.compressed = data.len() as u64;
        record.uncompressed = data.len() as u64;
        self.write_local_header(&record)?;
        self.out.write_all(data)?;
        self.records.push(record);
        Ok(())
    }

    /// Starts a file: writes its header now, and its data as it is read.
    fn start_deflated(&mut self, item: &Item, zip64: bool) -> std::io::Result<DeflatedEntry> {
        let mut record = self.record(item, S_IFREG, METHOD_DEFLATED, FLAG_DATA_DESCRIPTOR);
        record.zip64_local = zip64;
        self.write_local_header(&record)?;
        Ok(DeflatedEntry {
            record,
            encoder: DeflateEncoder::new(Vec::with_capacity(CHUNK_SIZE), Compression::default()),
            crc: Crc::new(),
            read: 0,
            start: self.out.written,
        })
    }

    /// Deflates more of a file, writing what the encoder produced so far, so memory stays around one chunk.
    fn write_deflated(&mut self, entry: &mut DeflatedEntry, data: &[u8]) -> std::io::Result<()> {
        entry.crc.update(data);
        entry.read += data.len() as u64;
        entry.encoder.write_all(data)?;
        self.drain(entry)
    }

    fn drain(&mut self, entry: &mut DeflatedEntry) -> std::io::Result<()> {
        let pending = entry.encoder.get_mut();
        self.out.write_all(pending)?;
        pending.clear();
        Ok(())
    }

    fn finish_deflated(&mut self, mut entry: DeflatedEntry) -> std::io::Result<()> {
        self.drain(&mut entry)?;
        let rest = entry.encoder.finish()?;
        self.out.write_all(&rest)?;
        let mut record = entry.record;
        record.crc = entry.crc.sum();
        record.compressed = self.out.written - entry.start;
        record.uncompressed = entry.read;
        let too_big =
            record.compressed >= u32::MAX as u64 || record.uncompressed >= u32::MAX as u64;
        if too_big && !record.zip64_local {
            return Err(std::io::Error::other("the file grew while compressing"));
        }
        let mut descriptor = Vec::with_capacity(24);
        put32(&mut descriptor, DATA_DESCRIPTOR_SIGNATURE);
        put32(&mut descriptor, record.crc);
        if record.zip64_local {
            put64(&mut descriptor, record.compressed);
            put64(&mut descriptor, record.uncompressed);
        } else {
            put32(&mut descriptor, record.compressed as u32);
            put32(&mut descriptor, record.uncompressed as u32);
        }
        self.out.write_all(&descriptor)?;
        self.records.push(record);
        Ok(())
    }

    fn write_central(&mut self, record: &CentralRecord) -> std::io::Result<()> {
        let mut zip64 = Vec::new();
        let uncompressed = clamp32(record.uncompressed);
        if uncompressed == u32::MAX {
            put64(&mut zip64, record.uncompressed);
        }
        let compressed = clamp32(record.compressed);
        if compressed == u32::MAX {
            put64(&mut zip64, record.compressed);
        }
        let offset = clamp32(record.offset);
        if offset == u32::MAX {
            put64(&mut zip64, record.offset);
        }
        let mut extra = timestamp_extra(record.modified);
        if !zip64.is_empty() {
            put16(&mut extra, EXTRA_ZIP64);
            put16(&mut extra, len16(zip64.len())?);
            extra.extend_from_slice(&zip64);
        }
        let needed = if record.zip64_local || !zip64.is_empty() {
            VERSION_ZIP64
        } else {
            VERSION_DEFLATE
        };
        let mut header = Vec::with_capacity(46 + record.name.len() + extra.len());
        put32(&mut header, CENTRAL_HEADER_SIGNATURE);
        put16(&mut header, VERSION_MADE_BY);
        put16(&mut header, needed);
        put16(&mut header, record.flags);
        put16(&mut header, record.method);
        put16(&mut header, record.dos_time);
        put16(&mut header, record.dos_date);
        put32(&mut header, record.crc);
        put32(&mut header, compressed);
        put32(&mut header, uncompressed);
        put16(&mut header, len16(record.name.len())?);
        put16(&mut header, len16(extra.len())?);

        put16(&mut header, 0);
        put16(&mut header, 0);
        put16(&mut header, 0);
        put32(&mut header, record.external);
        put32(&mut header, offset);
        header.extend_from_slice(&record.name);
        header.extend_from_slice(&extra);
        self.out.write_all(&header)
    }

    /// Writes the central directory and end records, and returns the output.
    fn finish(mut self) -> std::io::Result<W> {
        let directory_start = self.out.written;
        let records = std::mem::take(&mut self.records);
        let count = records.len() as u64;
        for record in &records {
            self.write_central(record)?;
        }
        let directory_size = self.out.written - directory_start;
        let needs_zip64 = count >= u16::MAX as u64
            || directory_start >= u32::MAX as u64
            || directory_size >= u32::MAX as u64;

        let mut end = Vec::new();
        if needs_zip64 {
            let zip64_end = self.out.written;
            put32(&mut end, ZIP64_END_SIGNATURE);
            put64(&mut end, 44);
            put16(&mut end, VERSION_MADE_BY);
            put16(&mut end, VERSION_ZIP64);
            put32(&mut end, 0);
            put32(&mut end, 0);
            put64(&mut end, count);
            put64(&mut end, count);
            put64(&mut end, directory_size);
            put64(&mut end, directory_start);
            put32(&mut end, ZIP64_LOCATOR_SIGNATURE);
            put32(&mut end, 0);
            put64(&mut end, zip64_end);
            put32(&mut end, 1);
        }
        put32(&mut end, END_SIGNATURE);
        put16(&mut end, 0);
        put16(&mut end, 0);
        let short_count = u16::try_from(count).unwrap_or(u16::MAX);
        put16(&mut end, short_count);
        put16(&mut end, short_count);
        put32(&mut end, clamp32(directory_size));
        put32(&mut end, clamp32(directory_start));
        put16(&mut end, 0);
        self.out.write_all(&end)?;
        Ok(self.out.inner)
    }
}
