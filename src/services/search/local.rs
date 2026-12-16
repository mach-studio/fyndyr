use crate::file_systems::entry::FileSystemEntry;
use crate::services::search::contents::ContentMatcher;
use crate::services::search::query::{name_matches, SearchMode, SearchOutcome, SearchQuery};
use ignore::{WalkBuilder, WalkState};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const BATCH_INTERVAL: Duration = Duration::from_millis(100);
const BATCH_SIZE: usize = 500;

/// Searches a local folder tree with a parallel walker, without ignore-file filtering, so results match `find`.
/// Doesn't follow symbolic links, never returns the root, and doesn't enter `query.skip_paths`.
///
/// `on_batch` receives results as they are found; returning false stops the search.
/// Setting `cancel` stops the search from another thread.
pub fn search_local(
    query: &SearchQuery,
    cancel: &AtomicBool,
    mut on_batch: impl FnMut(Vec<FileSystemEntry>) -> bool,
) -> SearchOutcome {
    let needle = query.text.to_lowercase();
    if needle.is_empty() {
        return SearchOutcome::default();
    }

    let contents = match query.mode {
        SearchMode::Name => None,
        SearchMode::Contents => match ContentMatcher::new(&query.text) {
            Ok(matcher) => Some(matcher),
            Err(e) => {
                tracing::error!("Caught an error building the search matcher: {}", e);
                return SearchOutcome::default();
            }
        },
    };

    let found = AtomicUsize::new(0);
    let capped = AtomicBool::new(false);
    let (tx, rx) = mpsc::channel::<FileSystemEntry>();

    let skip: Arc<HashSet<PathBuf>> = Arc::new(query.skip_paths.iter().cloned().collect());
    let walker = WalkBuilder::new(&query.root)
        .standard_filters(false)
        .hidden(!query.include_hidden)
        .follow_links(false)
        .filter_entry(move |entry| entry.depth() == 0 || !skip.contains(entry.path()))
        .build_parallel();

    thread::scope(|scope| {
        scope.spawn(|| {
            walker.run(|| {
                let tx = tx.clone();
                let mut searcher = ContentMatcher::searcher();
                let (needle, contents, found, capped) = (&needle, &contents, &found, &capped);

                Box::new(move |result| {
                    if cancel.load(Ordering::Relaxed) {
                        return WalkState::Quit;
                    }
                    let Ok(entry) = result else {
                        return WalkState::Continue;
                    };
                    if entry.depth() == 0 {
                        return WalkState::Continue;
                    }

                    let is_hit = match contents {
                        None => name_matches(&entry.file_name().to_string_lossy(), needle),
                        Some(matcher) => {
                            entry.file_type().is_some_and(|t| t.is_file())
                                && !too_large(&entry, query.max_content_size)
                                && matcher.file_matches(&mut searcher, entry.path())
                        }
                    };
                    if !is_hit {
                        return WalkState::Continue;
                    }

                    let Ok(metadata) = entry.metadata() else {
                        return WalkState::Continue;
                    };
                    if !query.include_readonly && metadata.permissions().readonly() {
                        return WalkState::Continue;
                    }

                    if found.fetch_add(1, Ordering::Relaxed) >= query.limit {
                        capped.store(true, Ordering::Relaxed);
                        return WalkState::Quit;
                    }

                    let hit = FileSystemEntry::from_local(entry.into_path(), metadata);
                    if tx.send(hit).is_err() {
                        return WalkState::Quit;
                    }
                    WalkState::Continue
                })
            });

            drop(tx);
        });

        send_batches(rx, cancel, &mut on_batch);
    });

    SearchOutcome {
        found: found.load(Ordering::Relaxed).min(query.limit),
        capped: capped.load(Ordering::Relaxed),
    }
}

fn too_large(entry: &ignore::DirEntry, max_size: Option<u64>) -> bool {
    max_size.is_some_and(|max| entry.metadata().is_ok_and(|m| m.len() > max))
}

/// Collects results from the walker threads and passes them on in batches.
fn send_batches(
    rx: mpsc::Receiver<FileSystemEntry>,
    cancel: &AtomicBool,
    on_batch: &mut impl FnMut(Vec<FileSystemEntry>) -> bool,
) {
    let mut batch = Vec::new();
    let mut last_sent = Instant::now();

    loop {
        let done = match rx.recv_timeout(BATCH_INTERVAL) {
            Ok(hit) => {
                batch.push(hit);
                false
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => true,
        };

        let due = batch.len() >= BATCH_SIZE || last_sent.elapsed() >= BATCH_INTERVAL;
        if !batch.is_empty() && (due || done) {
            if !on_batch(std::mem::take(&mut batch)) {
                cancel.store(true, Ordering::Relaxed);
            }
            last_sent = Instant::now();
        }

        if done {
            return;
        }
    }
}
