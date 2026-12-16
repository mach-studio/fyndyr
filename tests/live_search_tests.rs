mod common;
use common::FaultyFs;
use futures::StreamExt;
use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::message_handlers::search::{
    close_search, search_batch, search_changed, search_choose, search_commit, search_now,
    search_scope_changed,
};
use fyndyr::services::persistence::database::schema::Schema;
use fyndyr::services::search::query::{computer_root, SearchMode, SearchScope};
use fyndyr::ui::confirm_dialog::state::ConfirmDialog;
use fyndyr::ui::events::handle_event;
use fyndyr::ui::search::state::SEARCH_DEBOUNCE;
use fyndyr::ui::sidebar::selection::SidebarSelection;
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::Event;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

struct Fixture {
    _temp: tempfile::TempDir,
    folder: PathBuf,
    model: Fyndyr,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("Docs");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("alpha-name.txt"), "zzz").unwrap();
        fs::write(folder.join("beta.txt"), "alpha-inside").unwrap();
        let model = Fyndyr {
            schema: Schema::in_memory().unwrap(),
            active_entry: FileSystemEntry::new(folder.clone(), None),
            selected_sidebar: SidebarSelection::Favorite(0),
            ..Default::default()
        };
        Self {
            _temp: temp,
            folder,
            model,
        }
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .model
            .search
            .results
            .iter()
            .map(|entry| entry.name().to_string())
            .collect();
        names.sort();
        names
    }
}

fn finish(model: &mut Fyndyr, task: iced::Task<Message>) {
    common::finish_task(model, task);
}

/// Polls the debounce, then the search it starts.
fn finish_debounce(model: &mut Fyndyr, task: iced::Task<Message>) {
    let mut follow = Vec::new();
    if let Some(mut stream) = iced_runtime::task::into_stream(task) {
        futures::executor::block_on(async {
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(message) = action {
                    follow.push(fyndyr::app::update::update(model, message));
                }
            }
        });
    }
    for task in follow {
        finish(model, task);
    }
}

fn commit(model: &mut Fyndyr, generation: u64) {
    let task = search_commit(generation, model);
    finish(model, task);
}

#[test]
fn typing_starts_a_filename_search_without_a_dropdown_choice() {
    let mut f = Fixture::new();
    let task = search_changed("alpha".into(), &mut f.model);
    assert!(
        f.model.search.results.is_empty(),
        "the walk waits until the debounce fires"
    );
    assert!(!f.model.search.is_active());
    let generation = f.model.search.debounce_generation;
    drop(task);
    commit(&mut f.model, generation);
    assert_eq!(f.model.search.mode, SearchMode::Name);
    assert!(!f.model.search.contents_opt_in);
    assert_eq!(f.names(), vec!["alpha-name.txt".to_string()]);
    assert_eq!(f.model.search.root, f.folder);
}

#[test]
fn the_debounce_waits_and_then_searches_filenames() {
    let mut f = Fixture::new();
    let started = Instant::now();
    let task = search_changed("alpha".into(), &mut f.model);
    finish_debounce(&mut f.model, task);
    assert!(started.elapsed() >= SEARCH_DEBOUNCE);
    assert_eq!(f.names(), vec!["alpha-name.txt".to_string()]);
    assert_eq!(f.model.search.mode, SearchMode::Name);
}

#[test]
fn an_older_keystroke_cannot_replace_a_newer_query() {
    let mut f = Fixture::new();
    let first = search_changed("alpha".into(), &mut f.model);
    let stale = f.model.search.debounce_generation;
    let second = search_changed("beta".into(), &mut f.model);
    let current = f.model.search.debounce_generation;
    assert_ne!(stale, current);
    drop(first);
    drop(second);
    commit(&mut f.model, stale);
    assert!(f.names().is_empty());
    commit(&mut f.model, current);
    assert_eq!(f.names(), vec!["beta.txt".to_string()]);
    let walked = f.model.search.generation;
    let _ = search_batch(
        walked.saturating_sub(1),
        vec![FileSystemEntry::new(f.folder.join("alpha-name.txt"), None)],
        &mut f.model,
    );
    assert_eq!(f.names(), vec!["beta.txt".to_string()]);
}

#[test]
fn clearing_or_closing_drops_a_start_that_has_not_run() {
    for close in [false, true] {
        let mut f = Fixture::new();
        let task = search_changed("alpha".into(), &mut f.model);
        let generation = f.model.search.debounce_generation;
        if close {
            let _ = close_search(&mut f.model);
        } else {
            let _ = search_changed(String::new(), &mut f.model);
        }
        drop(task);
        commit(&mut f.model, generation);
        assert!(!f.model.search.is_active());
        assert!(f.model.search.results.is_empty());
        assert!(f.model.search.text.is_empty());
        assert!(!f.model.search.is_running());
    }
}

#[test]
fn a_finished_search_stays_closed_when_an_old_batch_arrives() {
    let mut f = Fixture::new();
    let generation = {
        let task = search_changed("alpha".into(), &mut f.model);
        let generation = f.model.search.debounce_generation;
        drop(task);
        commit(&mut f.model, generation);
        f.model.search.generation
    };
    let _ = close_search(&mut f.model);
    let _ = search_batch(
        generation,
        vec![FileSystemEntry::new(f.folder.join("late.txt"), None)],
        &mut f.model,
    );
    assert!(!f.model.search.is_active());
    assert!(f.model.search.results.is_empty());
}

#[test]
fn an_empty_query_does_not_scan() {
    let mut f = Fixture::new();
    let task = search_changed("   ".into(), &mut f.model);
    finish_debounce(&mut f.model, task);
    assert!(!f.model.search.is_active());
    assert!(f.model.search.results.is_empty());
    assert!(!f.model.search.is_running());
    assert_eq!(f.model.search.root, PathBuf::new());
}

#[test]
fn contents_is_explicit_and_further_typing_keeps_it() {
    let mut f = Fixture::new();
    let task = search_changed("alpha".into(), &mut f.model);
    let generation = f.model.search.debounce_generation;
    drop(task);
    commit(&mut f.model, generation);
    assert_eq!(f.names(), vec!["alpha-name.txt".to_string()]);

    let task = search_choose(SearchMode::Contents, &mut f.model);
    finish(&mut f.model, task);
    assert!(f.model.search.contents_opt_in);
    assert_eq!(f.model.search.mode, SearchMode::Contents);
    assert_eq!(f.names(), vec!["beta.txt".to_string()]);

    let task = search_changed("alpha".into(), &mut f.model);
    let generation = f.model.search.debounce_generation;
    drop(task);
    commit(&mut f.model, generation);
    assert_eq!(f.model.search.mode, SearchMode::Contents);
    assert_eq!(f.names(), vec!["beta.txt".to_string()]);

    let task = search_choose(SearchMode::Name, &mut f.model);
    finish(&mut f.model, task);
    assert!(!f.model.search.contents_opt_in);
    assert_eq!(f.names(), vec!["alpha-name.txt".to_string()]);

    let task = search_choose(SearchMode::Contents, &mut f.model);
    finish(&mut f.model, task);
    let _ = search_changed(String::new(), &mut f.model);
    assert!(!f.model.search.contents_opt_in);
    assert!(!f.model.search.is_active());
    assert!(f.model.search.results.is_empty());
}

#[test]
fn return_searches_immediately_and_a_dialog_still_owns_return() {
    let mut f = Fixture::new();
    f.model.search.text = "alpha".into();
    f.model.search.focused = true;
    let started = Instant::now();
    let task = search_now(&mut f.model);
    finish(&mut f.model, task);
    assert!(started.elapsed() < SEARCH_DEBOUNCE);
    assert_eq!(f.names(), vec!["alpha-name.txt".to_string()]);

    f.model.confirm_dialog = Some(ConfirmDialog::empty_trash());
    f.model.search.focused = true;
    let task = handle_event(
        &mut f.model,
        Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: Key::Named(Named::Enter),
            modified_key: Key::Named(Named::Enter),
            physical_key: iced::keyboard::key::Physical::Unidentified(
                iced::keyboard::key::NativeCode::Unidentified,
            ),
            location: iced::keyboard::Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
            repeat: false,
        }),
    );
    let mut messages = Vec::new();
    if let Some(mut stream) = iced_runtime::task::into_stream(task) {
        futures::executor::block_on(async {
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(message) = action {
                    messages.push(message);
                }
            }
        });
    }
    assert!(matches!(
        messages.as_slice(),
        [Message::ConfirmDialogAccepted]
    ));
}

#[test]
fn scope_switches_restart_inside_the_chosen_root() {
    let mut f = Fixture::new();
    let task = search_changed("alpha".into(), &mut f.model);
    let generation = f.model.search.debounce_generation;
    drop(task);
    commit(&mut f.model, generation);
    assert_eq!(f.model.search.root, f.folder);

    let away = search_scope_changed(SearchScope::Computer, &mut f.model);
    assert_eq!(f.model.search.scope, SearchScope::Computer);
    assert_eq!(f.model.search.root, computer_root(&f.folder));

    f.model.search.stop();
    drop(away);
    let back = search_scope_changed(SearchScope::Folder, &mut f.model);
    finish(&mut f.model, back);
    assert_eq!(f.model.search.scope, SearchScope::Folder);
    assert_eq!(f.model.search.root, f.folder);
    assert_eq!(f.names(), vec!["alpha-name.txt".to_string()]);
}

#[test]
fn a_remote_host_keeps_filename_search_and_refuses_contents() {
    let mut f = Fixture::new();
    f.model.file_system = Arc::new(FaultyFs::remote());
    let task = search_changed("alpha".into(), &mut f.model);
    let generation = f.model.search.debounce_generation;
    drop(task);
    commit(&mut f.model, generation);
    assert_eq!(f.model.search.mode, SearchMode::Name);
    assert_eq!(f.names(), vec!["alpha-name.txt".to_string()]);

    let task = search_choose(SearchMode::Contents, &mut f.model);
    finish(&mut f.model, task);
    assert!(!f.model.search.contents_opt_in);
    assert_eq!(f.model.search.mode, SearchMode::Name);
    assert_eq!(f.names(), vec!["alpha-name.txt".to_string()]);
}

#[test]
fn a_scope_change_before_the_first_result_does_not_scan_yet() {
    let mut f = Fixture::new();
    let task = search_changed("alpha".into(), &mut f.model);
    let generation = f.model.search.generation;
    let _ = search_scope_changed(SearchScope::Computer, &mut f.model);
    assert_eq!(f.model.search.scope, SearchScope::Computer);
    assert_eq!(f.model.search.generation, generation);
    assert_eq!(f.model.search.root, Path::new(""));
    drop(task);
    f.model.search.cancel_debounce();
}
