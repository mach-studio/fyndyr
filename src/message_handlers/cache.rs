use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::operations::PreviewRead;
use crate::message_handlers::entry::load_image_preview;
use crate::message_handlers::shared::get_image_handle;
use crate::services::persistence::cache::kind::CacheKind;
use crate::services::persistence::cache::load::CacheLoad;
use crate::ui::path::icon::text_page::{is_plain_text, preview_text};
use crate::ui::path::path_type::PathType;
use iced::Task;
use std::path::PathBuf;

const MAX_CACHE_SIZE: usize = 1000;
const MAX_TEXT_PREVIEW_BYTES: u64 = 2048;
// Previews loaded with a folder. Preloading a big folder's every item stalled the window; Get Info loads the rest on demand.
const MAX_PRELOADED: usize = 200;

/// Caches the start of files in the current folder that could be text, for the text-page icon.
/// Kinds that are never text (images, PDFs, archives) aren't read.
pub fn load_text_cache(model: &mut Fyndyr) -> Task<Message> {
    // Only uncached files, and only the first of a big folder
    let uncached_files: Vec<PathBuf> = model
        .file_system_entries
        .iter()
        .filter(|e| may_be_text(e) && has_preview(e))
        .map(|e| e.path.clone())
        .filter(|path| !model.text_previews_read.contains(path))
        .filter(|path| !model.image_previews_requested.contains(path))
        .filter(|path| !model.image_previews_failed.contains(path))
        .take(MAX_PRELOADED)
        .collect();

    if uncached_files.is_empty() {
        tracing::trace!("no uncached files to load");
        return Task::none();
    }

    tracing::trace!("caching {:?} text files", uncached_files.len());

    Task::batch(
        uncached_files
            .into_iter()
            .map(|path| load_text_preview(path, model)),
    )
}

/// Caches the start of one text file.
pub fn load_text_preview(path: PathBuf, model: &Fyndyr) -> Task<Message> {
    let fs = model.file_system.clone();
    Task::perform(
        async move {
            // Reads only the start of a regular file, never a link, pipe or device
            let bytes = fs
                .read_preview(&path, PreviewRead::Prefix(MAX_TEXT_PREVIEW_BYTES))
                .map_err(|e| e.to_string())?;

            let complete = (bytes.len() as u64) < MAX_TEXT_PREVIEW_BYTES;
            let plain_text = is_plain_text(&bytes, complete);
            Ok::<_, String>((
                path,
                String::from_utf8_lossy(&bytes).into_owned(),
                plain_text,
            ))
        },
        |result| match result {
            Ok((path, text, plain_text)) => Message::CacheLoaded {
                load: CacheLoad::Text {
                    path,
                    text,
                    plain_text,
                },
            },
            Err(error) => Message::CacheLoadFailed {
                kind: CacheKind::Text,
                error,
            },
        },
    )
}

/// Loads the preview Get Info shows for an item, if it isn't cached.
pub fn load_info_preview(entry: &FileSystemEntry, model: &mut Fyndyr) -> Task<Message> {
    if !has_preview(entry) {
        tracing::debug!("no preview for a link: {}", entry.path.display());
        return Task::none();
    }
    let kind = entry.kind();
    if kind.is_image() && !model.image_cache.contains_key(&entry.path) {
        load_image_preview(model, entry.clone())
    } else if may_be_text(entry) && !model.text_cache.contains_key(&entry.path) {
        load_text_preview(entry.path.clone(), model)
    } else {
        Task::none()
    }
}

/// Caches image thumbnails in the current folder.
pub fn load_image_cache(model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!(
        "loading {:?} to cache of {:?} images",
        model.active_entry,
        model.image_cache.len()
    );

    retain_visible_thumbnails(model);

    let fs = model.file_system.clone();

    let uncached_images: Vec<PathBuf> = model
        .file_system_entries
        .iter()
        .filter(|e| e.kind().is_image() && has_preview(e))
        .map(|e| e.path.clone())
        .filter(|path| !model.image_cache.contains_key(path))
        .take(MAX_PRELOADED)
        .collect();

    if uncached_images.is_empty() {
        tracing::trace!("no uncached images to load");
        return Task::none();
    }

    let tasks: Vec<Task<Message>> = uncached_images
        .into_iter()
        .map(|path| {
            model.image_previews_requested.insert(path.clone());
            let fs = fs.clone();
            Task::perform(
                async move {
                    let requested_path = path.clone();
                    get_image_handle(fs, path)
                        .await
                        .map_err(|error| (requested_path, error))
                },
                |result| match result {
                    Ok((path, handle)) => Message::CacheLoaded {
                        load: CacheLoad::Image { path, handle },
                    },
                    Err((path, error)) => Message::ImagePreviewFailed { path, error },
                },
            )
        })
        .collect();

    Task::batch(tasks)
}

/// Loads thumbnails for search results in icon view, as for a folder, capped at the first `MAX_PRELOADED`.
/// Called as results stream in, so the cap counts what this search already requested.
pub fn load_search_previews(model: &mut Fyndyr) -> Task<Message> {
    if !model.search.is_active() || model.path_type != PathType::Icon {
        return Task::none();
    }
    let wanted = search_previews_to_load(model);
    if wanted.is_empty() {
        return Task::none();
    }
    tracing::trace!("loading {} search result thumbnails", wanted.len());

    let tasks: Vec<Task<Message>> = wanted
        .into_iter()
        .map(|entry| {
            model.search.previews_requested.insert(entry.path.clone());
            if entry.kind().is_image() {
                load_image_preview(model, entry)
            } else {
                load_text_preview(entry.path, model)
            }
        })
        .collect();
    Task::batch(tasks)
}

/// Returns results that can have a thumbnail but don't yet, up to the search's remaining preload budget.
fn search_previews_to_load(model: &Fyndyr) -> Vec<FileSystemEntry> {
    let budget = MAX_PRELOADED.saturating_sub(model.search.previews_requested.len());
    model
        .search
        .results
        .iter()
        .filter(|e| !e.is_dir() && has_preview(e))
        .filter(|e| {
            let kind = e.kind();
            (kind.is_image() && !model.image_cache.contains_key(&e.path))
                || (may_be_text(e) && !model.text_previews_read.contains(&e.path))
        })
        .filter(|e| !model.search.previews_requested.contains(&e.path))
        .take(budget)
        .cloned()
        .collect()
}

/// Returns whether an item could be text, judged from the listing alone: not a folder, not a kind that is
/// never text (images, PDFs, archives, programs), and not an SVG. Anything else is read and judged by content.
pub fn may_be_text(entry: &FileSystemEntry) -> bool {
    use crate::file_systems::kind::Kind;
    if entry.is_dir() {
        return false;
    }
    if entry
        .path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg") || ext.eq_ignore_ascii_case("svgz"))
    {
        return false;
    }
    !matches!(
        entry.kind(),
        Kind::Image
            | Kind::Icon
            | Kind::Audio
            | Kind::Video
            | Kind::Archive
            | Kind::Pdf
            | Kind::Application
            | Kind::Font
            | Kind::Document
            | Kind::Folder
    )
}

/// Returns whether an item's preview can be read. Previews read only regular files, never through a link
/// (see `FileSystem::read_preview`), so links aren't requested.
pub fn has_preview(entry: &FileSystemEntry) -> bool {
    !entry.is_symlink()
}

pub fn cache_loaded(result: CacheLoad, model: &mut Fyndyr) -> Task<Message> {
    match result {
        CacheLoad::Image { path, handle } => {
            model.image_previews_requested.remove(&path);
            model.image_previews_failed.remove(&path);
            model.image_cache.insert(path, handle);
        }

        CacheLoad::Text {
            path,
            text,
            plain_text,
        } => {
            model.text_previews_read.insert(path.clone());
            if plain_text {
                model.text_pages.insert(path.clone());
                match preview_text(&text) {
                    Some(page) => model.page_texts.insert(path.clone(), page),
                    None => model.page_texts.remove(&path),
                };
            } else {
                model.text_pages.remove(&path);
                model.page_texts.remove(&path);
            }

            model.text_cache.insert(path, text);
        }
    }

    Task::none()
}

pub fn cache_load_failed(kind: CacheKind, error: String, _model: &mut Fyndyr) -> Task<Message> {
    tracing::warn!("Cache load failed for: {:?} {}", kind, error);

    Task::none()
}

pub fn image_preview_failed(path: PathBuf, error: String, model: &mut Fyndyr) -> Task<Message> {
    model.image_previews_requested.remove(&path);
    model.image_previews_failed.insert(path.clone());
    tracing::warn!("Image preview failed for {}: {}", path.display(), error);
    Task::none()
}

fn retain_visible_thumbnails(model: &mut Fyndyr) {
    // Keeps only thumbnails of visible entries, including search results while a search is shown
    let visible_paths: std::collections::HashSet<PathBuf> = model
        .file_system_entries
        .iter()
        .chain(model.search.results.iter())
        .chain(model.search.preview.iter())
        .chain(model.preview_column.iter())
        .map(|e| e.path.clone())
        .collect();

    model
        .image_cache
        .retain(|path, _| visible_paths.contains(path));

    // Enforces the cache size limit
    if model.image_cache.len() > MAX_CACHE_SIZE {
        let to_remove = model.image_cache.len() - MAX_CACHE_SIZE;
        let keys: Vec<PathBuf> = model.image_cache.keys().take(to_remove).cloned().collect();

        for key in keys {
            model.image_cache.remove(&key);
        }
    }
}
