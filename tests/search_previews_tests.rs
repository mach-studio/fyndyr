use fyndyr::app::model::*;
use fyndyr::file_systems::entry::*;
use fyndyr::message_handlers::cache::*;
use fyndyr::message_handlers::search::*;
use fyndyr::services::search::query::SearchMode;
use fyndyr::ui::path::path_type::*;
use std::path::PathBuf;
use std::sync::Once;

fn model() -> Fyndyr {
    static DATA_HOME: Once = Once::new();
    DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
    let mut model = Fyndyr::default();
    model.search.text = "horn".into();
    assert!(model.search.choose(SearchMode::Name));
    model
}

fn entry(path: &str) -> FileSystemEntry {
    FileSystemEntry::new(PathBuf::from(path), None)
}

fn results(model: &mut Fyndyr, paths: &[&str]) {
    let generation = model.search.generation;
    let entries = paths.iter().map(|p| entry(p)).collect();
    let _ = search_batch(generation, entries, model);
}

#[test]
fn icon_view_asks_for_image_and_text_thumbnails_of_results() {
    let mut model = model();
    model.path_type = PathType::Icon;
    results(
        &mut model,
        &[
            "/home/kenny/Pictures/horn.png",
            "/home/kenny/notes/horn.txt",
            "/home/kenny/Music/horn.flac",
            "/home/kenny/horn",
        ],
    );
    let asked = &model.search.previews_requested;
    assert!(asked.contains(&PathBuf::from("/home/kenny/Pictures/horn.png")));
    assert!(asked.contains(&PathBuf::from("/home/kenny/notes/horn.txt")));
    // A plain name could be text, so its start is read
    assert!(asked.contains(&PathBuf::from("/home/kenny/horn")));
    assert_eq!(asked.len(), 3, "no thumbnail for audio");
}

#[test]
fn text_search_results_get_a_text_thumbnail_whatever_their_name() {
    let mut model = model();
    model.path_type = PathType::Icon;
    results(
        &mut model,
        &[
            "/home/kenny/notes/horn.txt",
            "/home/kenny/notes/HORN.TXT",
            "/home/kenny/code/horn.rs",
            "/home/kenny/cfg/horn.toml",
            "/home/kenny/doc/horn.md",
            "/home/kenny/horn",
        ],
    );
    let asked = &model.search.previews_requested;
    assert!(asked.contains(&PathBuf::from("/home/kenny/notes/horn.txt")));
    assert!(asked.contains(&PathBuf::from("/home/kenny/notes/HORN.TXT")));
    assert!(asked.contains(&PathBuf::from("/home/kenny/code/horn.rs")));
    assert!(asked.contains(&PathBuf::from("/home/kenny/cfg/horn.toml")));
    assert!(asked.contains(&PathBuf::from("/home/kenny/doc/horn.md")));
    assert!(asked.contains(&PathBuf::from("/home/kenny/horn")));
    assert_eq!(asked.len(), 6);
}

#[test]
fn thumbnails_are_asked_for_once_and_capped_like_a_folder() {
    let mut model = model();
    model.path_type = PathType::Icon;
    let paths: Vec<String> = (0..300)
        .map(|i| format!("/home/kenny/p/horn{i}.png"))
        .collect();
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    results(&mut model, &refs[..150]);
    assert_eq!(model.search.previews_requested.len(), 150);

    results(&mut model, &refs[150..]);
    assert_eq!(model.search.previews_requested.len(), 200);
}

#[test]
fn list_view_loads_no_thumbnails_until_icon_view_is_picked() {
    let mut model = model();
    model.path_type = PathType::List;
    results(&mut model, &["/home/kenny/Pictures/horn.png"]);
    assert!(model.search.previews_requested.is_empty());

    model.path_type = PathType::Icon;
    let _ = load_search_previews(&mut model);
    assert_eq!(model.search.previews_requested.len(), 1);
}

#[test]
fn a_new_search_starts_its_own_thumbnails_and_preview() {
    let mut model = model();
    model.path_type = PathType::Icon;
    results(&mut model, &["/home/kenny/Pictures/horn.png"]);
    model.search.preview = Some(entry("/home/kenny/Pictures/horn.png"));
    model.search.restart(PathBuf::from("/home/kenny"));
    assert!(model.search.previews_requested.is_empty());
    assert!(model.search.preview.is_none());
    model.search.close();
    assert!(model.search.preview.is_none());
}

#[test]
fn one_selected_file_is_previewed_in_column_view() {
    let mut model = model();
    model.path_type = PathType::Column;
    results(
        &mut model,
        &["/home/kenny/Pictures/horn.png", "/home/kenny/horn"],
    );
    // Selected from the keyboard: no details, so the result's own entry is kept
    model
        .selected_entries
        .insert(entry("/home/kenny/Pictures/horn.png"));
    let _ = follow_search_preview(&mut model);
    assert_eq!(
        model.search.preview.as_ref().map(|e| e.path.clone()),
        Some(PathBuf::from("/home/kenny/Pictures/horn.png"))
    );

    model
        .selected_entries
        .insert(entry("/home/kenny/notes.txt"));
    let _ = follow_search_preview(&mut model);
    assert!(model.search.preview.is_none());

    model.selected_entries.clear();
    model
        .selected_entries
        .insert(entry("/home/kenny/Pictures/horn.png"));
    model.search.close();
    let _ = follow_search_preview(&mut model);
    assert!(model.search.preview.is_none());
}

#[test]
fn folders_and_selections_outside_the_results_have_no_preview() {
    let results = vec![
        entry("/home/kenny/horn"),
        entry("/home/kenny/Pictures/horn.png"),
    ];
    let mut selected = std::collections::HashSet::new();
    selected.insert(entry("/home/kenny/elsewhere.png"));
    assert!(search_preview_for(&selected, &results).is_none());
    selected.clear();
    selected.insert(entry("/home/kenny/Pictures/horn.png"));
    assert!(search_preview_for(&selected, &results).is_some());
}
