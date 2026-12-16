use futures::StreamExt;
use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::app::settings::Settings;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::file_systems::metadata::PathMetadata;
use fyndyr::message_handlers::cache::{has_preview, load_info_preview, load_search_previews};
use fyndyr::message_handlers::entry::{open_entry, with_details};
use fyndyr::message_handlers::settings::toggle_hidden_files;
use fyndyr::services::search::query::SearchMode;
use fyndyr::ui::events::handle_event;
use fyndyr::ui::path::list::sort_column::EntriesSortColumn;
use fyndyr::ui::path::path_type::PathType;
use fyndyr::ui::selection::{handle_navigation, primary_selected, NavigationDirection};
use fyndyr::ui::table::column::TableColumn;
use fyndyr::ui::table::column_widths::ColumnWidths;
use fyndyr::ui::table::widgets::table_overhead;
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::Event;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Keyboard(iced::keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: iced::keyboard::key::Physical::Unidentified(
            iced::keyboard::key::NativeCode::Unidentified,
        ),
        location: iced::keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    })
}

fn messages(model: &mut Fyndyr, event: Event) -> Vec<Message> {
    let task = handle_event(model, event);
    let mut out = Vec::new();
    if let Some(mut stream) = iced_runtime::task::into_stream(task) {
        futures::executor::block_on(async {
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(message) = action {
                    out.push(message);
                }
            }
        });
    }
    out
}

/// Returns what a keyboard selection used to hold: the path, no details.
fn path_only(path: &Path) -> FileSystemEntry {
    FileSystemEntry::new(path.to_path_buf(), None)
}

/// Returns an item as the folder listing reads it from disk.
fn listed(path: &Path) -> FileSystemEntry {
    FileSystemEntry::from_local(path.to_path_buf(), fs::symlink_metadata(path).unwrap())
}

/// Returns a folder holding a folder, a file, a link to each, and a broken link.
fn folder() -> (
    tempfile::TempDir,
    PathBuf,
    PathBuf,
    PathBuf,
    PathBuf,
    PathBuf,
) {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("Projects");
    fs::create_dir(&sub).unwrap();
    let file = dir.path().join("notes.txt");
    fs::write(&file, "hello").unwrap();
    let dir_link = dir.path().join("to Projects");
    symlink(&sub, &dir_link).unwrap();
    let file_link = dir.path().join("to notes.txt");
    symlink(&file, &file_link).unwrap();
    let broken = dir.path().join("to nothing.txt");
    symlink(dir.path().join("gone.txt"), &broken).unwrap();
    (dir, sub, file, dir_link, file_link, broken)
}

#[test]
fn an_item_without_details_is_looked_up_on_disk() {
    let (_dir, sub, file, dir_link, file_link, broken) = folder();
    let model = Fyndyr::default();

    let folder = with_details(path_only(&sub), &model);
    assert!(
        folder.is_dir(),
        "a folder without details opens as a folder"
    );
    assert!(folder.is_real_dir());

    let file = with_details(path_only(&file), &model);
    assert!(file.metadata.is_some());
    assert!(!file.is_dir(), "a file still goes to its application");

    let link = with_details(path_only(&dir_link), &model);
    assert!(link.is_symlink());
    assert!(link.is_dir(), "a link to a folder opens as that folder");
    assert!(!link.is_real_dir());

    let file_link = with_details(path_only(&file_link), &model);
    assert!(file_link.is_symlink() && !file_link.is_dir());

    let broken = with_details(path_only(&broken), &model);
    assert!(broken.is_broken_link() && !broken.is_dir());
}

#[test]
fn details_already_known_are_kept_and_listed_ones_are_used() {
    let listed_dir = FileSystemEntry::new(
        PathBuf::from("/nowhere/Remote folder"),
        Some(PathMetadata {
            is_dir: true,
            ..PathMetadata::default()
        }),
    );
    let model = Fyndyr {
        file_system_entries: vec![listed_dir.clone()],
        ..Fyndyr::default()
    };

    let found = with_details(path_only(&listed_dir.path), &model);
    assert!(found.is_dir());

    let unknown = with_details(path_only(Path::new("/nowhere/else")), &model);
    assert!(unknown.metadata.is_none() && !unknown.is_dir());
}

#[test]
fn opening_a_path_only_folder_navigates_into_it() {
    for target in ["Projects", "to Projects"] {
        let (dir, ..) = folder();
        let path = dir.path().join(target);
        let mut model = Fyndyr {
            active_entry: listed(dir.path()),
            ..Fyndyr::default()
        };
        let _ = open_entry(path_only(&path), &mut model);
        assert_eq!(
            model.active_entry.path, path,
            "{target} is opened in the window, not handed to xdg-open"
        );
        assert!(model.active_entry.is_dir());
    }
}

#[test]
fn keyboard_selection_keeps_details_and_cmd_down_opens_the_folder() {
    let (dir, sub, file, ..) = folder();
    let mut model = Fyndyr {
        path_type: PathType::List,
        active_entry: listed(dir.path()),
        file_system_entries: vec![listed(&sub), listed(&file)],
        ..Fyndyr::default()
    };
    let _ = handle_navigation(&mut model, NavigationDirection::Down, false, false);
    let selected = primary_selected(&model).expect("Down selects the first item");
    assert_eq!(selected.path, sub);
    assert!(
        selected.metadata.is_some(),
        "the selection keeps its details"
    );

    let produced = messages(
        &mut model,
        press(Key::Named(Named::ArrowDown), Modifiers::COMMAND),
    );
    match produced.as_slice() {
        [Message::OpenEntry { entry }] => {
            assert_eq!(entry.path, sub);
            assert!(entry.is_dir());
        }
        other => panic!("expected one OpenEntry, got {other:?}"),
    }

    let _ = handle_navigation(&mut model, NavigationDirection::Down, false, true);
    assert_eq!(model.selected_entries.len(), 2);
    assert!(model.selected_entries.iter().all(|e| e.metadata.is_some()));
}

fn settings_file() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/settings.toml"),
        &path,
    )
    .unwrap();
    (dir, path)
}

#[test]
fn toggling_show_hidden_writes_settings_and_a_reload_reads_it() {
    let (_dir, path) = settings_file();
    let (settings, problem) = Settings::load_from(&path);
    assert!(problem.is_none());
    assert!(!settings.show_hidden_files);
    let mut model = Fyndyr::new(&settings);
    model.settings_path = Some(path.clone());

    toggle_hidden_files(&mut model);
    let (reloaded, problem) = Settings::load_from(&path);
    assert!(problem.is_none());
    assert!(reloaded.show_hidden_files, "Show Hidden survives a restart");
    assert!(reloaded.show_readonly_files);

    // Only changed lines are rewritten; comments stay
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("# Ask before Empty Trash"));
    assert!(text.contains("show_hidden_files = true"));
    assert_eq!(text.matches("show_hidden_files").count(), 1);

    toggle_hidden_files(&mut model);
    assert!(!Settings::load_from(&path).0.show_hidden_files);
}

#[test]
fn cmd_shift_period_saves_show_hidden() {
    let (_dir, path) = settings_file();
    let mut model = Fyndyr {
        settings_path: Some(path.clone()),
        ..Fyndyr::default()
    };
    let _ = messages(
        &mut model,
        press(
            Key::Character(".".into()),
            Modifiers::COMMAND | Modifiers::SHIFT,
        ),
    );
    assert!(model.settings.show_hidden_files);
    assert!(Settings::load_from(&path).0.show_hidden_files);
}

#[test]
fn saving_one_setting_keeps_other_edits_and_never_replaces_a_bad_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");

    let mut settings = Settings {
        show_hidden_files: true,
        ..Settings::default()
    };
    settings
        .save_keys_to(&path, &["show_hidden_files"])
        .unwrap();
    assert!(Settings::load_from(&path).0.show_hidden_files);

    // Settings changed by hand meanwhile are kept; missing keys are added
    fs::write(&path, "theme_name = \"Nord\"\n").unwrap();
    settings.theme_name = "Dracula".to_string();
    settings
        .save_keys_to(&path, &["show_hidden_files", "show_readonly_files"])
        .unwrap();
    let (reloaded, _) = Settings::load_from(&path);
    assert_eq!(reloaded.theme_name, "Nord");
    assert!(reloaded.show_hidden_files);

    fs::write(&path, "show_hidden_files = = nope\n").unwrap();
    assert!(settings
        .save_keys_to(&path, &["show_hidden_files"])
        .is_err());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "show_hidden_files = = nope\n"
    );
}

#[test]
fn a_model_without_a_settings_path_saves_nothing() {
    let mut model = Fyndyr::default();
    assert!(model.settings_path.is_none());
    toggle_hidden_files(&mut model);
    assert!(model.settings.show_hidden_files);
}

#[test]
fn kind_column_minimum_fits_common_kinds() {
    assert!(EntriesSortColumn::Kind.width_limits().min >= 90.0);
}

#[test]
fn a_narrow_window_takes_width_from_name_before_kind() {
    let widths = ColumnWidths::<EntriesSortColumn>::default();
    let overhead = table_overhead(EntriesSortColumn::ALL.len());
    let fixed: f32 = [
        EntriesSortColumn::Name,
        EntriesSortColumn::DateModified,
        EntriesSortColumn::Size,
    ]
    .iter()
    .map(|c| widths.width(*c))
    .sum();
    let kind_min = EntriesSortColumn::Kind.width_limits().min;

    let wide = widths.fitted(fixed + overhead + 400.0, overhead);
    assert_eq!(wide, widths);

    let available = fixed + overhead + kind_min - 200.0;
    let narrow = widths.fitted(available, overhead);
    let name = narrow.width(EntriesSortColumn::Name);
    assert!((name - (widths.width(EntriesSortColumn::Name) - 200.0)).abs() < 0.01);
    assert_eq!(
        narrow.width(EntriesSortColumn::Size),
        widths.width(EntriesSortColumn::Size)
    );

    let tiny = widths.fitted(100.0, overhead);
    assert_eq!(
        tiny.width(EntriesSortColumn::Name),
        EntriesSortColumn::Name.width_limits().min
    );
}

#[test]
fn links_are_not_asked_for_a_preview() {
    let (_dir, _sub, file, _dir_link, file_link, broken) = folder();
    assert!(has_preview(&listed(&file)));
    assert!(!has_preview(&listed(&file_link)));
    assert!(!has_preview(&listed(&broken)));

    let mut model = Fyndyr::default();
    let task = load_info_preview(&listed(&file_link), &mut model);
    assert!(iced_runtime::task::into_stream(task).is_none());
    let task = load_info_preview(&listed(&broken), &mut model);
    assert!(iced_runtime::task::into_stream(task).is_none());
    let task = load_info_preview(&listed(&file), &mut model);
    assert!(iced_runtime::task::into_stream(task).is_some());
}

#[test]
fn search_thumbnails_skip_links() {
    let (dir, _sub, _file, _dir_link, file_link, broken) = folder();
    let mut model = Fyndyr {
        path_type: PathType::Icon,
        active_entry: listed(dir.path()),
        ..Fyndyr::default()
    };
    model.search.text = "to".to_string();
    model.search.choose(SearchMode::Name);
    model.search.results = vec![listed(&file_link), listed(&broken)];
    assert!(model.search.is_active());
    let task = load_search_previews(&mut model);
    assert!(iced_runtime::task::into_stream(task).is_none());
    assert!(model.search.previews_requested.is_empty());
}
