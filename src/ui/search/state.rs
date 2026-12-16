use crate::file_systems::entry::FileSystemEntry;
use crate::services::search::query::{SearchMode, SearchScope};
use crate::ui::table::rows::ScrollWindow;
use iced::task::Handle;
use iced::widget::Id;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Debounce delay after the last keystroke, so a burst of typing shares one search.
pub const SEARCH_DEBOUNCE: Duration = Duration::from_millis(200);

/// The toolbar search field and the results it shows.
#[derive(Debug)]
pub struct SearchState {
    /// Text in the search field.
    pub text: String,
    /// Text of the search being shown; can differ from `text` while a keystroke is still debounced.
    pub searched_text: Option<String>,
    pub mode: SearchMode,
    /// Whether Contents was chosen; typing searches filenames until then.
    pub contents_opt_in: bool,
    /// This computer or the current folder.
    pub scope: SearchScope,
    /// The toolbar field has the keyboard, so Return edits the query rather than renaming.
    pub focused: bool,
    pub input_id: Id,
    /// Scrollable of the results list, and its scroll offset.
    pub results_id: Id,
    pub scroll: ScrollWindow,
    pub icon_results_id: Id,
    pub icon_scroll: ScrollWindow,
    pub column_results_id: Id,
    pub column_scroll: ScrollWindow,
    /// Folder being searched.
    pub root: PathBuf,
    pub results: Vec<FileSystemEntry>,
    pub capped: bool,
    /// The file selected in the Search Results column, previewed next to it.
    pub preview: Option<FileSystemEntry>,
    /// Results whose thumbnails were requested in this search, so each loads once.
    pub previews_requested: HashSet<PathBuf>,
    /// Identifies the latest search, so results from older searches are ignored.
    pub generation: u64,
    /// Identifies the latest keystroke; a delayed start with any other id is ignored.
    pub debounce_generation: u64,
    cancel: Arc<AtomicBool>,
    task: Option<Handle>,
    debounce: Option<Handle>,
}

impl Default for SearchState {
    fn default() -> Self {
        Self {
            text: String::new(),
            searched_text: None,
            mode: SearchMode::default(),
            contents_opt_in: false,
            scope: SearchScope::default(),
            focused: false,
            input_id: Id::unique(),
            results_id: Id::unique(),
            scroll: ScrollWindow::default(),
            icon_results_id: Id::unique(),
            icon_scroll: ScrollWindow::default(),
            column_results_id: Id::unique(),
            column_scroll: ScrollWindow::default(),
            root: PathBuf::new(),
            results: Vec::new(),
            capped: false,
            preview: None,
            previews_requested: HashSet::new(),
            generation: 0,
            debounce_generation: 0,
            cancel: Arc::new(AtomicBool::new(false)),
            task: None,
            debounce: None,
        }
    }
}

impl SearchState {
    /// Creates a search field in `scope` (`search_scope` in settings.toml). Scope changes while searching last for the session.
    pub fn new(scope: SearchScope) -> Self {
        Self {
            scope,
            ..Self::default()
        }
    }

    /// Returns whether results replace the folder contents.
    pub fn is_active(&self) -> bool {
        self.searched_text.is_some()
    }

    /// Returns Filenames, unless Contents was chosen and this host supports it.
    pub fn live_mode(&self, contents_available: bool) -> SearchMode {
        if self.contents_opt_in && contents_available {
            SearchMode::Contents
        } else {
            SearchMode::Name
        }
    }

    /// Handles edited search text. An empty query returns to the folder. A new query keeps the current results
    /// until the debounced search replaces them, and drops batches still in flight.
    pub fn edit(&mut self, text: String) {
        self.text = text;
        if self.text.trim().is_empty() {
            self.stop();
            self.searched_text = None;
            self.results.clear();
            self.capped = false;
            self.preview = None;
            self.previews_requested.clear();
            self.contents_opt_in = false;
            self.mode = SearchMode::default();
            return;
        }
        if self.is_active() && self.searched_text.as_deref() != Some(self.text.trim()) {
            self.stop();
        }
    }

    /// Forgets a keystroke that hasn't started yet, so its delayed start won't run.
    pub fn cancel_debounce(&mut self) {
        self.debounce = None;
        self.debounce_generation = self.debounce_generation.wrapping_add(1);
    }

    /// Starts waiting for the next search and returns the id its start must present.
    pub fn arm_debounce(&mut self) -> u64 {
        self.cancel_debounce();
        self.debounce_generation
    }

    /// Returns whether a delayed start with `id` is still current and there is something to scan.
    pub fn accept_debounce(&self, generation: u64) -> bool {
        generation == self.debounce_generation && !self.text.trim().is_empty()
    }

    pub fn set_debounce(&mut self, handle: Handle) {
        self.debounce = Some(handle.abort_on_drop());
    }

    /// Switches between Filenames and Contents. Returns whether there is something to search for.
    pub fn choose(&mut self, mode: SearchMode) -> bool {
        let text = self.text.trim();
        if text.is_empty() {
            return false;
        }
        self.mode = mode;
        self.searched_text = Some(text.to_string());
        true
    }

    /// Stops the running search, if any, and forgets its results.
    /// Returns the cancel flag and generation for the next search.
    pub fn restart(&mut self, root: PathBuf) -> (Arc<AtomicBool>, u64) {
        self.stop();
        self.results.clear();
        self.capped = false;
        self.preview = None;
        self.previews_requested.clear();
        self.scroll.scroll_y = 0.0;
        self.icon_scroll.scroll_y = 0.0;
        self.column_results_id = Id::unique();
        self.column_scroll = ScrollWindow::default();
        self.root = root;
        self.cancel = Arc::new(AtomicBool::new(false));
        (self.cancel.clone(), self.generation)
    }

    /// Returns whether a search is running.
    pub fn is_running(&self) -> bool {
        self.task.is_some()
    }

    /// Keeps the task handle so the task is aborted when the search is replaced.
    pub fn set_task(&mut self, handle: Handle) {
        self.task = Some(handle.abort_on_drop());
    }

    /// Records that the search finished on its own.
    pub fn finished(&mut self, capped: bool) {
        self.capped = capped;
        self.task = None;
    }

    /// Stops the running search and invalidates batches already queued in the UI.
    pub fn stop(&mut self) {
        self.generation += 1;
        self.cancel.store(true, Ordering::Relaxed);
        self.task = None;
    }

    /// Clears the search field and returns to the folder view, resetting Contents to Filenames but keeping the scope.
    /// A pending search can't start after this.
    pub fn close(&mut self) {
        self.stop();
        self.cancel_debounce();
        self.focused = false;
        self.contents_opt_in = false;
        self.mode = SearchMode::default();
        self.text.clear();
        self.searched_text = None;
        self.results.clear();
        self.capped = false;
        self.preview = None;
        self.previews_requested.clear();
    }
}

/// Why Contents is disabled on a remote host: it would download every file.
pub const REMOTE_CONTENTS_REASON: &str = "Only on this computer, not on remote hosts";
