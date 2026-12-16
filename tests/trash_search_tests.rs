//! All searches and mutations use temporary fixtures, never the OS Trash API.
mod common;

use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::file_systems::operations::FsError;
use fyndyr::message_handlers::listing::folder_listed;
use fyndyr::message_handlers::mutations::{mutation_finished, MutationResult};
use fyndyr::message_handlers::search::{
    close_search, search_batch, search_changed, search_choose, search_location,
    search_scope_changed,
};
use fyndyr::services::persistence::database::schema::Schema;
use fyndyr::services::search::query::{SearchMode, SearchScope};
use fyndyr::ui::jobs::state::JobContext;
use fyndyr::ui::path::path_type::PathType;
use fyndyr::ui::search::results::shown_items;
use fyndyr::ui::sidebar::selection::SidebarSelection;
use std::fs;
use std::path::PathBuf;

struct Fixture {
    _temp: tempfile::TempDir,
    files: PathBuf,
    model: Fyndyr,
}

fn entry(path: impl Into<PathBuf>) -> FileSystemEntry {
    FileSystemEntry::new(path.into(), None)
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let files = temp.path().join("Trash/files");
        fs::create_dir_all(files.join("folder")).unwrap();
        fs::create_dir(temp.path().join("Trash/info")).unwrap();
        fs::create_dir(temp.path().join("outside")).unwrap();
        for path in [
            files.join("needle"),
            files.join("folder/nested-needle"),
            temp.path().join("Trash/info/metadata-needle"),
            temp.path().join("outside/outside-needle"),
        ] {
            fs::write(path, b"needle content").unwrap();
        }
        let mut model = Fyndyr {
            schema: Schema::in_memory().unwrap(),
            active_entry: entry(files.clone()),
            selected_sidebar: SidebarSelection::Trash,
            ..Default::default()
        };
        // Overrides the displayed bin so even a failing test scans only this fixture
        model.trash_item.entry = entry(files.clone());
        model.settings.show_hidden_files = true;
        model.settings.show_readonly_files = true;
        Self {
            _temp: temp,
            files,
            model,
        }
    }

    fn search(&mut self, mode: SearchMode) {
        let _ = search_changed("needle".into(), &mut self.model);
        let task = search_choose(mode, &mut self.model);
        common::finish_task(&mut self.model, task);
    }

    fn context(&self) -> JobContext {
        JobContext {
            file_system: self.model.file_system.id(),
            folder: self.model.operation_folder().to_path_buf(),
            sidebar: self.model.selected_sidebar.clone(),
        }
    }
}

#[test]
fn filename_and_contents_searches_are_confined_to_payloads() {
    for mode in [SearchMode::Name, SearchMode::Contents] {
        let mut f = Fixture::new();
        f.model.search.scope = SearchScope::Computer;
        f.search(mode);
        assert_eq!(f.model.search.root, f.files);
        assert_eq!(
            f.model.search.scope,
            SearchScope::Computer,
            "keep Favorites preference"
        );
        assert_eq!(f.model.search.results.len(), 2);
        assert!(f
            .model
            .search
            .results
            .iter()
            .all(|item| item.path.starts_with(&f.files)));
        assert!(!f.model.search.is_running());
    }
}

#[test]
fn scope_messages_cannot_expand_trash_search_to_the_computer() {
    let mut f = Fixture::new();
    f.model.search.scope = SearchScope::Computer;
    let generation = f.model.search.generation;
    let _ = search_scope_changed(SearchScope::Folder, &mut f.model);
    assert_eq!(f.model.search.scope, SearchScope::Computer);
    assert_eq!(f.model.search.generation, generation);
    assert_eq!(
        search_location(&f.model),
        (SearchScope::Folder, f.files.clone())
    );

    f.model.active_entry = entry(f.files.join("folder"));
    f.search(SearchMode::Name);
    assert_eq!(f.model.search.results.len(), 2);
}

#[cfg(unix)]
#[test]
fn search_never_follows_a_link_out_of_trash() {
    use std::os::unix::fs::symlink;
    let mut f = Fixture::new();
    symlink(
        f._temp.path().join("outside"),
        f.files.join("linked-folder"),
    )
    .unwrap();
    f.search(SearchMode::Contents);
    assert_eq!(f.model.search.results.len(), 2);
    assert!(f
        .model
        .search
        .results
        .iter()
        .all(|item| !item.path.starts_with(f.files.join("linked-folder"))));
}

#[test]
fn closing_or_clearing_discards_queued_results_and_hidden_selections() {
    for clear_by_typing in [false, true] {
        let mut f = Fixture::new();
        f.search(SearchMode::Name);
        let stale = f.model.search.generation;
        f.model
            .selected_entries
            .insert(entry(f.files.join("needle")));
        if clear_by_typing {
            let _ = search_changed(String::new(), &mut f.model);
        } else {
            let _ = close_search(&mut f.model);
        }
        let _ = search_batch(
            stale,
            vec![entry(f.files.join("late-needle"))],
            &mut f.model,
        );
        assert!(f.model.search.results.is_empty());
        assert!(f.model.selected_entries.is_empty());
        assert!(!f.model.search.is_active());
    }
}

#[test]
fn a_new_query_clears_old_selection_and_rejects_old_batches() {
    let mut f = Fixture::new();
    f.search(SearchMode::Name);
    let stale = f.model.search.generation;
    f.model
        .selected_entries
        .insert(entry(f.files.join("needle")));
    let _ = search_changed("nested".into(), &mut f.model);
    let task = search_choose(SearchMode::Name, &mut f.model);
    assert!(f.model.selected_entries.is_empty());
    let _ = search_batch(stale, vec![entry(f.files.join("wrong"))], &mut f.model);
    common::finish_task(&mut f.model, task);
    assert_eq!(f.model.search.results.len(), 1);
    assert_eq!(
        f.model.search.results[0].path,
        f.files.join("folder/nested-needle")
    );
}

#[test]
fn ordinary_mutations_stay_blocked_in_every_search_view() {
    for view in [PathType::List, PathType::Icon, PathType::Column] {
        let mut f = Fixture::new();
        f.search(SearchMode::Name);
        f.model.path_type = view;
        f.model
            .selected_entries
            .insert(entry(f.files.join("needle")));
        assert_eq!(shown_items(&f.model).len(), 2);
        for message in [
            Message::Trash,
            Message::PasteItem,
            Message::Duplicate,
            Message::NewFile,
        ] {
            let _ = fyndyr::app::update::update(&mut f.model, message);
            assert_eq!(f.model.shutdown.pending_mutations(), 0);
            assert!(f.model.jobs.is_empty());
        }
        assert!(f.files.join("needle").exists());
    }
}

#[test]
fn late_column_listing_cannot_select_an_unshown_folder_item() {
    let mut f = Fixture::new();
    f.search(SearchMode::Name);
    f.model.path_type = PathType::Column;
    let generation = f.model.folder_load.advance();
    let _ = folder_listed(
        generation,
        f.files.clone(),
        Ok(vec![entry(f.files.join("not-a-match"))]),
        &mut f.model,
    );
    assert!(f.model.selected_entries.is_empty());
    assert_eq!(shown_items(&f.model).len(), 2);
}

#[test]
fn restore_completion_reruns_query_and_drops_already_queued_matches() {
    let mut f = Fixture::new();
    f.search(SearchMode::Name);
    let old_generation = f.model.search.generation;
    let moved = f.files.join("needle");
    let context = f.context();
    let id = f.model.shutdown.start_mutation().unwrap();
    fs::rename(&moved, f._temp.path().join("recovered")).unwrap();
    let task = mutation_finished(
        id,
        "Restore",
        context,
        Ok(MutationResult::Restored {
            paths: vec![moved.clone()],
            errors: vec![],
            is_empty: false,
        }),
        &mut f.model,
    );
    let _ = search_batch(old_generation, vec![entry(moved)], &mut f.model);
    common::finish_task(&mut f.model, task);
    assert!(f.model.search.is_active());
    assert_eq!(f.model.search.text, "needle");
    assert_eq!(f.model.search.results.len(), 1);
    assert_eq!(
        f.model.search.results[0].path,
        f.files.join("folder/nested-needle")
    );
}

#[test]
fn empty_trash_completion_refreshes_search_instead_of_leaving_old_results() {
    let mut f = Fixture::new();
    f.search(SearchMode::Name);
    let context = f.context();
    let id = f.model.shutdown.start_mutation().unwrap();

    fs::remove_dir_all(&f.files).unwrap();
    fs::create_dir(&f.files).unwrap();
    let task = mutation_finished(
        id,
        "Empty Trash",
        context,
        Ok(MutationResult::EmptiedTrash { is_empty: true }),
        &mut f.model,
    );
    common::finish_task(&mut f.model, task);
    assert!(f.model.search.results.is_empty());
    assert!(f.model.trash_is_empty);
    assert!(f.model.search.is_active());
}

#[test]
fn a_cleanup_failure_after_a_move_also_refreshes_results() {
    let mut f = Fixture::new();
    f.search(SearchMode::Name);
    let moved = f.files.join("needle");
    let context = f.context();
    let id = f.model.shutdown.start_mutation().unwrap();
    fs::rename(&moved, f._temp.path().join("recovered")).unwrap();
    let task = mutation_finished(
        id,
        "Restore",
        context,
        Ok(MutationResult::Restored {
            paths: vec![],
            errors: vec![FsError::unsupported(&moved, "Metadata cleanup")],
            is_empty: false,
        }),
        &mut f.model,
    );
    common::finish_task(&mut f.model, task);
    assert_eq!(f.model.search.results.len(), 1);
    assert!(!f.model.toasts.items().is_empty());
}

#[cfg(target_os = "linux")]
#[test]
fn restore_menu_accepts_whole_matches_and_disables_nested_matches() {
    use fyndyr::ui::context_menu::item::ContextMenuItem;
    use fyndyr::ui::trash::context_menu::add_restore_action;
    // Only constructs paths; never touches the real Trash
    let files = fyndyr::utils::get_os_trash();
    for (path, expected) in [
        (files.join("whole-match"), true),
        (files.join("folder/nested-match"), false),
    ] {
        let mut menu = Vec::new();
        add_restore_action(&mut menu, &entry(path), &Default::default());
        assert!(
            matches!(&menu[0], ContextMenuItem::Action { action, enabled, .. }
            if matches!(action.as_ref(), Message::RestoreTrash { .. }) && *enabled == expected)
        );
    }
}

#[test]
fn returning_to_favorites_keeps_the_users_general_scope_preference() {
    let mut f = Fixture::new();
    f.model.search.scope = SearchScope::Computer;
    assert_eq!(
        search_location(&f.model),
        (SearchScope::Folder, f.files.clone())
    );
    f.model.selected_sidebar = SidebarSelection::Favorite(0);
    f.model.active_entry = entry(f._temp.path().join("outside"));
    let (scope, root) = search_location(&f.model);
    assert_eq!(scope, SearchScope::Computer);
    assert_eq!(root, SearchScope::Computer.root(&f.model.active_entry.path));
    let _ = search_scope_changed(SearchScope::Folder, &mut f.model);
    assert_eq!(
        search_location(&f.model),
        (SearchScope::Folder, f._temp.path().join("outside"))
    );
}
