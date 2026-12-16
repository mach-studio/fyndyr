use fyndyr::file_systems::entry::*;
use fyndyr::file_systems::local::*;
use fyndyr::file_systems::metadata::*;
use fyndyr::file_systems::operations::*;
use fyndyr::services::search::query::*;
use fyndyr::services::search::remote::*;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The local disk acting as a remote host: each listing takes `delay`, like an SFTP round trip, and listings are recorded.
struct SlowRemote {
    local: FileSystemLocal,
    delay: Duration,
    listed: Mutex<Vec<PathBuf>>,
}

impl SlowRemote {
    fn new(delay: Duration) -> Self {
        Self {
            local: FileSystemLocal::new(),
            delay,
            listed: Mutex::new(Vec::new()),
        }
    }
}

impl FileSystem for SlowRemote {
    fn id(&self) -> FileSystemId {
        FileSystemId::Remote(uuid::Uuid::nil())
    }
    fn list_dir(&self, path: &Path) -> FsResult<Vec<FileSystemEntry>> {
        std::thread::sleep(self.delay);
        self.listed.lock().unwrap().push(path.to_path_buf());
        self.local.list_dir(path)
    }
    fn metadata(&self, path: &Path) -> FsResult<Option<PathMetadata>> {
        self.local.metadata(path)
    }
    fn entry_type(&self, path: &Path) -> FsResult<Option<EntryType>> {
        self.local.entry_type(path)
    }
    fn create_file(&self, path: &Path) -> FsResult<()> {
        self.local.create_file(path)
    }
    fn create_dir(&self, path: &Path) -> FsResult<()> {
        self.local.create_dir(path)
    }
    fn rename(&self, from: &Path, to: &Path) -> FsResult<()> {
        self.local.rename(from, to)
    }
    fn open_reader(&self, path: &Path) -> FsResult<Box<dyn Read + Send>> {
        self.local.open_reader(path)
    }
    fn create_writer(&self, path: &Path, mode: u32) -> FsResult<Box<dyn FileWriter>> {
        self.local.create_writer(path, mode)
    }
    fn read_link(&self, path: &Path) -> FsResult<PathBuf> {
        self.local.read_link(path)
    }
    fn create_symlink(&self, target: &Path, link: &Path) -> FsResult<()> {
        self.local.create_symlink(target, link)
    }
    fn remove_file(&self, path: &Path) -> FsResult<()> {
        self.local.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> FsResult<()> {
        self.local.remove_dir(path)
    }
    fn read_preview(&self, path: &Path, read: PreviewRead) -> FsResult<Vec<u8>> {
        self.local.read_preview(path, read)
    }
}

fn tree() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let deeper = home.join("Photos/Deep/Deeper");
    std::fs::create_dir_all(&deeper).unwrap();
    std::fs::create_dir_all(home.join(".cache")).unwrap();
    std::fs::create_dir_all(home.join("proc")).unwrap();
    for file in [
        "Beach.jpg",
        "notes.txt",
        ".beach-hidden",
        "Photos/beach-2026.png",
        "Photos/Deep/Deeper/beach-deep.txt",
        ".cache/beach-cached",
        "proc/beach-virtual",
    ] {
        std::fs::write(home.join(file), "x").unwrap();
    }
    std::os::unix::fs::symlink("Photos", home.join("link-to-photos")).unwrap();
    (dir, home)
}

fn search(fs: &dyn FileSystem, query: &SearchQuery) -> (SearchOutcome, Vec<PathBuf>) {
    let mut found = Vec::new();
    let outcome = search_file_system(fs, query, &AtomicBool::new(false), |batch| {
        found.extend(batch.into_iter().map(|e| e.path));
        true
    });
    (outcome, found)
}

fn names(paths: &[PathBuf], root: &Path) -> Vec<String> {
    let mut names: Vec<String> = paths
        .iter()
        .map(|p| p.strip_prefix(root).unwrap().display().to_string())
        .collect();
    names.sort();
    names
}

#[test]
fn test_remote_filename_search_finds_matches_in_every_subfolder_ignoring_case() {
    let (_dir, home) = tree();
    let fs = SlowRemote::new(Duration::ZERO);
    let (outcome, found) = search(
        &fs,
        &SearchQuery::new(home.clone(), "BEACH", SearchMode::Name),
    );
    assert_eq!(
        names(&found, &home),
        [
            ".beach-hidden",
            ".cache/beach-cached",
            "Beach.jpg",
            "Photos/Deep/Deeper/beach-deep.txt",
            "Photos/beach-2026.png",
            "proc/beach-virtual",
        ]
    );
    assert_eq!(
        outcome,
        SearchOutcome {
            found: 6,
            capped: false
        }
    );
}

#[test]
fn test_remote_search_does_not_follow_links_to_folders() {
    let (_dir, home) = tree();
    let fs = SlowRemote::new(Duration::ZERO);
    let (_, found) = search(
        &fs,
        &SearchQuery::new(home.clone(), "photos", SearchMode::Name),
    );
    // The link matches by name, but nothing is found through it
    assert_eq!(names(&found, &home), ["Photos", "link-to-photos"]);
    assert!(!fs
        .listed
        .lock()
        .unwrap()
        .contains(&home.join("link-to-photos")));
}

#[test]
fn test_remote_search_reads_folders_breadth_first() {
    let (_dir, home) = tree();
    let fs = SlowRemote::new(Duration::ZERO);
    let (_, found) = search(
        &fs,
        &SearchQuery::new(home.clone(), "beach", SearchMode::Name),
    );

    let deep = found
        .iter()
        .position(|p| p.ends_with("beach-deep.txt"))
        .unwrap();
    let top = found.iter().position(|p| p.ends_with("Beach.jpg")).unwrap();
    assert!(top < deep);
    let listed = fs.listed.lock().unwrap();
    assert_eq!(listed[0], home);
    assert_eq!(listed.last().unwrap(), &home.join("Photos/Deep/Deeper"));
}

#[test]
fn test_remote_search_leaves_out_hidden_items_and_skipped_folders() {
    let (_dir, home) = tree();
    let fs = SlowRemote::new(Duration::ZERO);
    let mut query = SearchQuery::new(home.clone(), "beach", SearchMode::Name);
    query.include_hidden = false;
    query.skip_paths = vec![home.join("proc")];
    let (_, found) = search(&fs, &query);
    assert_eq!(
        names(&found, &home),
        [
            "Beach.jpg",
            "Photos/Deep/Deeper/beach-deep.txt",
            "Photos/beach-2026.png"
        ]
    );
    let listed = fs.listed.lock().unwrap();
    assert!(!listed.contains(&home.join(".cache")));
    assert!(!listed.contains(&home.join("proc")));
}

#[test]
fn test_remote_search_stops_at_the_limit() {
    let (_dir, home) = tree();
    let fs = SlowRemote::new(Duration::ZERO);
    let mut query = SearchQuery::new(home, "beach", SearchMode::Name);
    query.limit = 2;
    let (outcome, found) = search(&fs, &query);
    assert_eq!(found.len(), 2);
    assert_eq!(
        outcome,
        SearchOutcome {
            found: 2,
            capped: true
        }
    );
}

#[test]
fn test_remote_search_finds_nothing_by_contents_or_for_empty_text() {
    let (_dir, home) = tree();
    let fs = SlowRemote::new(Duration::ZERO);
    let (outcome, found) = search(
        &fs,
        &SearchQuery::new(home.clone(), "x", SearchMode::Contents),
    );
    assert!(found.is_empty());
    assert_eq!(outcome, SearchOutcome::default());
    let (_, found) = search(&fs, &SearchQuery::new(home, "", SearchMode::Name));
    assert!(found.is_empty());
}

#[test]
fn test_remote_search_skips_folders_it_cannot_read() {
    let dir = tempfile::tempdir().unwrap();
    let fs = SlowRemote::new(Duration::ZERO);
    let missing = dir.path().join("gone");
    let (outcome, found) = search(&fs, &SearchQuery::new(missing, "a", SearchMode::Name));
    assert!(found.is_empty());
    assert!(!outcome.capped);
}

#[test]
fn test_slow_remote_search_hands_over_a_few_matches_before_it_finishes() {
    // Matches spread over slow folders must not wait for the end
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    std::fs::write(root.join("match-first"), "x").unwrap();
    for i in 0..20 {
        std::fs::create_dir(root.join(format!("folder{i:02}"))).unwrap();
    }
    let fs = SlowRemote::new(Duration::from_millis(15));
    let start = Instant::now();
    let mut first_batch_at = None;
    let outcome = search_file_system(
        &fs,
        &SearchQuery::new(root, "match", SearchMode::Name),
        &AtomicBool::new(false),
        |_| {
            first_batch_at.get_or_insert(start.elapsed());
            true
        },
    );
    let total = start.elapsed();
    assert_eq!(outcome.found, 1);
    let first = first_batch_at.unwrap();
    assert!(
        first < total - Duration::from_millis(100),
        "{first:?} of {total:?}"
    );
}

#[test]
fn test_cancelled_remote_search_reads_no_more_folders() {
    let (_dir, home) = tree();
    let fs = SlowRemote::new(Duration::ZERO);
    let cancel = AtomicBool::new(true);
    let outcome = search_file_system(
        &fs,
        &SearchQuery::new(home, "beach", SearchMode::Name),
        &cancel,
        |_| true,
    );
    assert_eq!(outcome.found, 0);
    assert!(fs.listed.lock().unwrap().is_empty());
}
