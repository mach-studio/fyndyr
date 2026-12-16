use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::operations::FileSystem;
use crate::services::search::query::{
    is_hidden_name, name_matches, SearchMode, SearchOutcome, SearchQuery,
};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

// Over SFTP each folder is a round trip, so results are sent on a timer as well as by batch size.
const BATCH_INTERVAL: Duration = Duration::from_millis(100);
const BATCH_SIZE: usize = 200;

/// Searches by name through the `FileSystem` trait, for non-local folders (e.g. SFTP).
/// Contents search isn't supported, since it would download every file.
///
/// Reads folders breadth first, so matches near the top appear first. Doesn't follow folder links,
/// doesn't enter `query.skip_paths`, skips unreadable folders, and never returns the root.
///
/// `on_batch` receives results as they are found; returning false stops the search.
/// Setting `cancel` stops the search from another thread.
pub fn search_file_system(
    fs: &dyn FileSystem,
    query: &SearchQuery,
    cancel: &AtomicBool,
    mut on_batch: impl FnMut(Vec<FileSystemEntry>) -> bool,
) -> SearchOutcome {
    let needle = query.text.to_lowercase();
    let mut outcome = SearchOutcome::default();
    if needle.is_empty() || query.mode != SearchMode::Name {
        return outcome;
    }

    let mut pending: VecDeque<PathBuf> = VecDeque::from([query.root.clone()]);
    let mut batch = Vec::new();
    let mut last_sent = Instant::now();

    while let Some(dir) = pending.pop_front() {
        if cancel.load(Ordering::Relaxed) {
            return outcome;
        }

        let entries = match fs.list_dir(&dir) {
            Ok(entries) => entries,
            Err(e) => {
                tracing::debug!("search skipped {}: {}", dir.display(), e);
                continue;
            }
        };

        for entry in entries {
            if cancel.load(Ordering::Relaxed) {
                return outcome;
            }

            let name = entry.name();
            if !query.include_hidden && is_hidden_name(&name) {
                continue;
            }
            if query.skip_paths.contains(&entry.path) {
                continue;
            }
            if entry.is_real_dir() {
                pending.push_back(entry.path.clone());
            }
            if !name_matches(&name, &needle) || (!query.include_readonly && entry.is_readonly()) {
                continue;
            }

            if outcome.found >= query.limit {
                outcome.capped = true;
                if !batch.is_empty() {
                    on_batch(batch);
                }
                return outcome;
            }
            outcome.found += 1;
            batch.push(entry);

            if batch.len() >= BATCH_SIZE {
                if !on_batch(std::mem::take(&mut batch)) {
                    return outcome;
                }
                last_sent = Instant::now();
            }
        }

        // One folder can take a while to read, so checks the clock after each
        if !batch.is_empty() && last_sent.elapsed() >= BATCH_INTERVAL {
            if !on_batch(std::mem::take(&mut batch)) {
                return outcome;
            }
            last_sent = Instant::now();
        }
    }

    if !batch.is_empty() {
        on_batch(batch);
    }
    outcome
}
