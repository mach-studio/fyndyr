use crate::app::message::{Message, SearchMessage};
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::message_handlers::cache::{load_info_preview, load_search_previews};
use crate::services::background::on_thread;
use crate::services::search::local::search_local;
use crate::services::search::query::{SearchMode, SearchOutcome, SearchQuery, SearchScope};
use crate::services::search::remote::search_file_system;
use crate::services::search::volumes::{
    local_skip_paths, remote_skip_paths, COMPUTER_MAX_CONTENT_SIZE,
};
use crate::services::sort::apply::sort_file_system_entries;
use crate::ui::path::path_type::PathType;
use crate::ui::search::state::SEARCH_DEBOUNCE;
use crate::ui::sidebar::selection::SidebarSelection;
use futures::channel::mpsc;
use futures::StreamExt;
use iced::widget::operation;
use iced::widget::operation::scrollable::RelativeOffset;
use iced::widget::operation::Animation;
use iced::Task;
use std::sync::atomic::Ordering;

enum SearchEvent {
    Batch(Vec<FileSystemEntry>),
    Done(SearchOutcome),
}

/// Handles the toolbar search field and its results.
pub fn update_search(message: SearchMessage, model: &mut Fyndyr) -> Task<Message> {
    match message {
        SearchMessage::Changed { search_text } => search_changed(search_text, model),
        SearchMessage::Choose { mode } => search_choose(mode, model),
        SearchMessage::Commit { generation } => search_commit(generation, model),
        SearchMessage::ScopeChanged { scope } => search_scope_changed(scope, model),
        SearchMessage::Batch {
            generation,
            entries,
        } => search_batch(generation, entries, model),
        SearchMessage::Done {
            generation,
            outcome,
        } => search_done(generation, outcome, model),
        SearchMessage::Clear => clear_search(model),
        SearchMessage::Close => close_search(model),
        SearchMessage::Focus => focus_search_field(model),
    }
}

/// Cmd/Ctrl+F: focuses the search field. Only folder and Trash views have one.
pub fn focus_search_field(model: &mut Fyndyr) -> Task<Message> {
    if !matches!(
        model.selected_sidebar,
        SidebarSelection::Favorite(_) | SidebarSelection::Trash
    ) {
        return Task::none();
    }
    model.search.focused = true;
    operation::focus(model.search.input_id.clone())
}

pub fn search_changed(search_text: String, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("search text: {}", search_text);

    model.search.focused = true;
    let was_active = model.search.is_active();
    model.search.edit(search_text);
    if was_active && !model.search.is_active() {
        clear_search_selection(model);
        // A cleared query isn't searched, and a pending start must not reopen it
        model.search.cancel_debounce();
        return Task::none();
    }
    schedule_live_search(model)
}

/// Enter in the search field: searches the current text now. An empty field does nothing.
pub fn search_now(model: &mut Fyndyr) -> Task<Message> {
    model.search.cancel_debounce();
    begin_live_search(model)
}

/// Starts a debounced search, unless a newer keystroke, a cleared field or a closed search superseded it.
pub fn search_commit(generation: u64, model: &mut Fyndyr) -> Task<Message> {
    if !model.search.accept_debounce(generation) {
        return Task::none();
    }
    model.search.cancel_debounce();
    begin_live_search(model)
}

fn schedule_live_search(model: &mut Fyndyr) -> Task<Message> {
    if model.search.text.trim().is_empty() {
        model.search.cancel_debounce();
        return Task::none();
    }
    let generation = model.search.arm_debounce();
    let (task, handle) = Task::perform(
        on_thread(move || {
            std::thread::sleep(SEARCH_DEBOUNCE);
        }),
        move |_| Message::Search(SearchMessage::Commit { generation }),
    )
    .abortable();
    model.search.set_debounce(handle);
    task
}

fn begin_live_search(model: &mut Fyndyr) -> Task<Message> {
    let mode = model.search.live_mode(model.file_system.is_local());
    if model.search.choose(mode) {
        start_search(model)
    } else {
        Task::none()
    }
}

/// Handles choosing Contents or Filenames. A pending keystroke must not start the previous mode afterwards.
/// Contents search on a remote host is refused.
pub fn search_choose(mode: SearchMode, model: &mut Fyndyr) -> Task<Message> {
    model.search.cancel_debounce();
    if mode == SearchMode::Contents && !model.file_system.is_local() {
        model.search.contents_opt_in = false;
        return Task::none();
    }
    model.search.contents_opt_in = mode == SearchMode::Contents;
    if model.search.choose(mode) {
        start_search(model)
    } else {
        Task::none()
    }
}

/// Handles the This Computer / current folder scope buttons: searches again if a search is shown.
pub fn search_scope_changed(scope: SearchScope, model: &mut Fyndyr) -> Task<Message> {
    if model.is_trash_location() || model.search.scope == scope {
        return Task::none();
    }
    model.search.scope = scope;

    if model.search.text.trim().is_empty() || !model.search.is_active() {
        return Task::none();
    }
    model.search.cancel_debounce();
    begin_live_search(model)
}

pub fn search_batch(
    generation: u64,
    entries: Vec<FileSystemEntry>,
    model: &mut Fyndyr,
) -> Task<Message> {
    if model.search.is_active() && generation == model.search.generation {
        model.search.results.extend(entries);
        sort_file_system_entries(&mut model.search.results, &model.sort_entry_state);
        return load_search_previews(model);
    }
    Task::none()
}

/// Updates the Search Results preview: shows the single selected file, like a folder's column, or nothing otherwise.
/// Called after selection changes and view switches.
pub fn follow_search_preview(model: &mut Fyndyr) -> Task<Message> {
    if !model.search.is_active() {
        model.search.preview = None;
        return Task::none();
    }
    model.search.preview = search_preview_for(&model.selected_entries, &model.search.results);
    match model.search.preview.clone() {
        Some(entry) if model.path_type == PathType::Column => load_info_preview(&entry, model),
        _ => Task::none(),
    }
}

/// Returns the single selected result to preview, as the search found it (keyboard selections lack details).
pub fn search_preview_for(
    selected: &std::collections::HashSet<FileSystemEntry>,
    results: &[FileSystemEntry],
) -> Option<FileSystemEntry> {
    if selected.len() != 1 {
        return None;
    }
    let chosen = selected.iter().next()?;
    results
        .iter()
        .find(|e| e.path == chosen.path)
        .filter(|e| !e.is_dir())
        .cloned()
}

pub fn search_done(generation: u64, outcome: SearchOutcome, model: &mut Fyndyr) -> Task<Message> {
    if model.search.is_active() && generation == model.search.generation {
        tracing::trace!("search done: {:?}", outcome);
        model.search.finished(outcome.capped);
    }
    Task::none()
}

pub fn close_search(model: &mut Fyndyr) -> Task<Message> {
    model.search.close();
    clear_search_selection(model);
    Task::none()
}

/// Clear button: clears the search like Escape, leaving the cursor in the field.
pub fn clear_search(model: &mut Fyndyr) -> Task<Message> {
    model.search.close();
    clear_search_selection(model);

    model.search.focused = true;
    operation::focus(model.search.input_id.clone())
}

/// Cancels any running search and starts a new one for the chosen text, mode and scope, on its own thread.
fn start_search(model: &mut Fyndyr) -> Task<Message> {
    let (scope, root) = search_location(model);
    clear_search_selection(model);
    model.select_first_column = None;
    model.rename_state = None;
    model.context_menu_state = None;
    let (cancel, generation) = model.search.restart(root);
    model.column_strip = Default::default();
    let is_local = model.file_system.is_local();

    if !is_local {
        model.search.mode = SearchMode::Name;
    }

    let Some(text) = model.search.searched_text.clone() else {
        return Task::none();
    };

    let mut query = SearchQuery::new(model.search.root.clone(), &text, model.search.mode);
    query.include_hidden = model.settings.show_hidden_files;
    query.include_readonly = model.settings.show_readonly_files;

    let fs = model.file_system.clone();
    let whole_computer = scope == SearchScope::Computer;
    let (tx, rx) = mpsc::unbounded();

    std::thread::spawn(move || {
        // Reading the mount table can take a moment, so it runs off the UI thread
        if whole_computer {
            query.skip_paths = if is_local {
                local_skip_paths()
            } else {
                remote_skip_paths()
            };
            query.max_content_size = Some(COMPUTER_MAX_CONTENT_SIZE);
        }
        if cancel.load(Ordering::Relaxed) {
            return;
        }

        let on_batch = |batch| tx.unbounded_send(SearchEvent::Batch(batch)).is_ok();
        let outcome = if fs.is_local() {
            search_local(&query, &cancel, on_batch)
        } else {
            search_file_system(fs.as_ref(), &query, &cancel, on_batch)
        };

        let _ = tx.unbounded_send(SearchEvent::Done(outcome));
    });

    let (task, handle) = Task::stream(rx.map(move |event| match event {
        SearchEvent::Batch(entries) => Message::Search(SearchMessage::Batch {
            generation,
            entries,
        }),
        SearchEvent::Done(outcome) => Message::Search(SearchMessage::Done {
            generation,
            outcome,
        }),
    }))
    .abortable();

    model.search.set_task(handle);

    let scroll_to_top = Task::batch([
        operation::scrollable::snap_to(
            model.search.results_id.clone(),
            RelativeOffset::START,
            Animation::Instant,
        ),
        operation::scrollable::snap_to(
            model.search.icon_results_id.clone(),
            RelativeOffset::START,
            Animation::Instant,
        ),
    ]);
    let columns_to_top = Task::batch([
        operation::scrollable::snap_to(
            model.search.column_results_id.clone(),
            RelativeOffset::START,
            Animation::Instant,
        ),
        operation::scrollable::snap_to(
            model.column_strip.id.clone(),
            RelativeOffset::START,
            Animation::Instant,
        ),
    ]);
    Task::batch([task, scroll_to_top, columns_to_top])
}

/// Returns the Trash search root: only the home Trash's files folder, not its metadata. Keeps the user's scope preference.
pub fn search_location(model: &Fyndyr) -> (SearchScope, std::path::PathBuf) {
    if model.is_trash_location() {
        (SearchScope::Folder, model.trash_item.entry.path.clone())
    } else {
        (
            model.search.scope,
            model.search.scope.root(&model.active_entry.path),
        )
    }
}

fn clear_search_selection(model: &mut Fyndyr) {
    model.selected_entries.clear();
    model.anchor_entry = None;
    model.search.preview = None;
    model.drag_state = None;
}

/// Reruns an active Trash search after a mutation, which may have moved files even if it reported an error.
/// Queued answers from the old query are stale.
pub fn refresh_trash_search(model: &mut Fyndyr) -> Task<Message> {
    if model.is_trash_location() && model.search.is_active() {
        start_search(model)
    } else {
        Task::none()
    }
}
