//! Background probes for the folder icons' empty or full state. No file system reads in `view()`.
use crate::app::{message::Message, model::Fyndyr};
use crate::file_systems::operations::FileSystemId;
use crate::services::background::on_thread;
use crate::services::generation::Generation;
use crate::ui::path::icon::content::icon_entry_range;
use crate::ui::path::list::content::shown_entries;
use crate::ui::path::path_type::PathType;
use crate::ui::search::results::shown_items;
use iced::Task;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

const BATCH_SIZE: usize = 32;
const CACHE_LIMIT: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Context {
    fs: FileSystemId,
    folder: Generation,
    column: Generation,
    search: u64,
}

impl Context {
    fn of(model: &Fyndyr) -> Self {
        Self {
            fs: model.file_system.id(),
            folder: model.folder_load,
            column: model.column_load,
            search: model.search.generation,
        }
    }
}

#[derive(Debug, Default)]
pub struct FolderIconChecks {
    context: Option<Context>,
    epoch: u64,
    pending: bool,
    checked: HashSet<PathBuf>,
    cancel: Arc<AtomicBool>,
}

impl Drop for FolderIconChecks {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Only the grid's built range and an open info heading need child probes;
/// the listing already gives the active folder's empty/full state.
pub fn candidates(model: &Fyndyr) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(path) = model
        .info_overlay
        .as_ref()
        .and_then(|info| info.stats_path())
    {
        paths.push(path);
    }
    if model.path_type == PathType::Icon {
        let shown = shown_entries(shown_items(model), model);
        let scroll = if model.search.is_active() {
            &model.search.icon_scroll
        } else {
            &model.icon_scroll
        };
        for index in icon_entry_range(scroll, shown.len(), model) {
            let entry = shown[index];
            if entry.is_real_dir() && !entry.is_symlink() {
                paths.push(entry.path.clone());
            }
        }
    }
    let mut seen = HashSet::new();
    paths.retain(|path| seen.insert(path.clone()));
    paths
}

pub fn synchronize(model: &mut Fyndyr) {
    if model.shutdown.is_active() {
        let checks = &mut model.folder_icon_checks;
        if !checks.cancel.swap(true, Ordering::Relaxed) {
            checks.epoch = checks.epoch.wrapping_add(1);
            checks.pending = false;
            checks.context = None;
        }
        return;
    }
    let context = Context::of(model);
    if model.folder_icon_checks.context.as_ref() != Some(&context) {
        let checks = &mut model.folder_icon_checks;
        checks.cancel.store(true, Ordering::Relaxed);
        checks.cancel = Arc::new(AtomicBool::new(false));
        checks.epoch = checks.epoch.wrapping_add(1);
        checks.context = Some(context.clone());
        checks.pending = false;
        checks.checked.clear();
        // Refreshing rechecks children; keeps successful current-folder listings
        let active = model.active_entry.path.clone();
        let operation = model.operation_folder().to_path_buf();
        model
            .folder_emptiness
            .retain(|(fs, path), _| *fs == context.fs && (path == &active || path == &operation));
    }
}

pub fn load(model: &mut Fyndyr) -> Task<Message> {
    synchronize(model);
    if model.shutdown.is_active() {
        return Task::none();
    }
    let context = Context::of(model);
    if model.folder_icon_checks.pending || model.is_loading_folder {
        return Task::none();
    }
    let wanted = candidates(model);
    if model.folder_emptiness.len() >= CACHE_LIMIT
        || model.folder_icon_checks.checked.len() >= CACHE_LIMIT
    {
        model
            .folder_emptiness
            .retain(|(fs, path), _| *fs == context.fs && wanted.contains(path));
        model
            .folder_icon_checks
            .checked
            .retain(|path| wanted.contains(path));
    }
    let paths: Vec<PathBuf> = wanted
        .into_iter()
        .filter(|path| {
            !model
                .folder_emptiness
                .contains_key(&(context.fs, path.clone()))
                && !model.folder_icon_checks.checked.contains(path)
        })
        .take(BATCH_SIZE)
        .collect();
    if paths.is_empty() {
        return Task::none();
    }
    model.folder_icon_checks.pending = true;
    let epoch = model.folder_icon_checks.epoch;
    let fs = model.file_system.clone();
    let cancel = model.folder_icon_checks.cancel.clone();
    Task::perform(
        async move {
            let fallback = paths.clone();
            on_thread(move || {
                let mut results = Vec::new();
                for path in paths {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let empty = fs.directory_is_empty(&path).ok();
                    results.push((path, empty));
                }
                results
            })
            .await
            .unwrap_or_else(|| fallback.into_iter().map(|path| (path, None)).collect())
        },
        move |results| Message::FolderIconsLoaded { epoch, results },
    )
}

pub fn loaded(
    epoch: u64,
    results: Vec<(PathBuf, Option<bool>)>,
    model: &mut Fyndyr,
) -> Task<Message> {
    if epoch != model.folder_icon_checks.epoch
        || model.folder_icon_checks.context.as_ref() != Some(&Context::of(model))
    {
        return Task::none();
    }
    model.folder_icon_checks.pending = false;
    let fs = model.file_system.id();
    for (path, empty) in results {
        model.folder_icon_checks.checked.insert(path.clone());
        if let Some(empty) = empty {
            model.folder_emptiness.insert((fs, path), empty);
        }
    }
    Task::none()
}
