use fyndyr::app::model::*;
use fyndyr::file_systems::entry::*;
use fyndyr::file_systems::metadata::*;
use fyndyr::file_systems::operations::*;
use fyndyr::file_systems::tagged_entries::*;
use fyndyr::message_handlers::drop::*;
use fyndyr::message_handlers::entry::*;
use fyndyr::message_handlers::favorite::*;
use fyndyr::message_handlers::hover::*;
use fyndyr::services::drag_and_drop::payload::*;
use fyndyr::services::drag_and_drop::rules::*;
use fyndyr::services::drag_and_drop::shared::*;
use fyndyr::services::drag_and_drop::state::*;
use fyndyr::services::file_ops::progress::*;
use fyndyr::ui::drag_and_drop::entry::*;
use fyndyr::ui::events::*;
use fyndyr::ui::favorite::sidebar_content::*;
use fyndyr::ui::favorite::sidebar_item::*;
use fyndyr::ui::hover::event::*;
use fyndyr::ui::hover::target::*;
use fyndyr::ui::jobs::state::*;
use fyndyr::ui::sidebar::selection::*;
use fyndyr::ui::table::rows::*;
use iced::keyboard::{self, key, Key, Modifiers};
use iced::{mouse, window, Event, Point};
use std::fs;
use std::path::{Path, PathBuf};

fn p(path: &str) -> PathBuf {
    PathBuf::from(path)
}

#[test]
fn test_drop_moves_on_one_file_system_and_copies_across() {
    assert_eq!(drop_action(true, false), DropAction::Move);
    assert_eq!(drop_action(true, true), DropAction::Copy);
    assert_eq!(drop_action(false, false), DropAction::Copy);
    assert_eq!(drop_action(false, true), DropAction::Copy);
}

#[test]
fn test_copy_key_is_option_on_macos_and_ctrl_elsewhere() {
    let (copy_key, other) = if cfg!(target_os = "macos") {
        (Modifiers::ALT, Modifiers::CTRL)
    } else {
        (Modifiers::CTRL, Modifiers::ALT)
    };
    assert!(copy_key_held(copy_key));
    assert!(!copy_key_held(other));
    assert!(!copy_key_held(Modifiers::SHIFT));
    assert!(!copy_key_held(Modifiers::empty()));
}

#[test]
fn test_drop_into_a_dragged_folder_or_inside_it_is_ignored() {
    let dragged = [p("/a/b"), p("/a/c.txt")];
    assert_eq!(paths_to_drop(&dragged, Path::new("/a/b"), true), None);
    assert_eq!(paths_to_drop(&dragged, Path::new("/a/b/deep"), true), None);
}

#[test]
fn test_drop_into_the_folder_the_items_are_in_is_ignored() {
    let dragged = [p("/a/b"), p("/a/c.txt")];
    assert_eq!(paths_to_drop(&dragged, Path::new("/a"), true), None);
}

#[test]
fn test_items_already_in_the_folder_are_left_out() {
    let dragged = [p("/a/x/one.txt"), p("/a/two.txt")];
    assert_eq!(
        paths_to_drop(&dragged, Path::new("/a/x"), true),
        Some(vec![p("/a/two.txt")])
    );
}

#[test]
fn test_a_folder_whose_name_starts_the_same_is_not_inside() {
    let dragged = [p("/a/b")];
    assert_eq!(
        paths_to_drop(&dragged, Path::new("/a/bc"), true),
        Some(vec![p("/a/b")])
    );
}

#[test]
fn test_paths_on_another_file_system_are_not_compared() {
    let dragged = [p("/a/b")];
    assert_eq!(
        paths_to_drop(&dragged, Path::new("/a/b"), false),
        Some(vec![p("/a/b")])
    );
    assert_eq!(paths_to_drop(&[], Path::new("/x"), false), None);
}

#[test]
fn test_press_on_a_selected_item_keeps_the_selection_for_a_drag() {
    assert_eq!(
        press_selection(true, Modifiers::empty()),
        PressSelection::KeepUntilRelease
    );
    assert_eq!(
        press_selection(false, Modifiers::empty()),
        PressSelection::Only
    );
    assert_eq!(
        press_selection(false, Modifiers::SHIFT),
        PressSelection::Range
    );
    assert_eq!(
        press_selection(false, Modifiers::COMMAND),
        PressSelection::Toggle
    );
    assert_eq!(
        press_selection(true, Modifiers::COMMAND),
        PressSelection::Toggle
    );
}

#[test]
fn test_favorite_insert_index_by_half() {
    assert_eq!(favorite_insert_index(0, 3.0, 26.0), 0);
    assert_eq!(favorite_insert_index(0, 20.0, 26.0), 1);
    assert_eq!(favorite_insert_index(4, 12.9, 26.0), 4);
    assert_eq!(favorite_insert_index(4, 13.0, 26.0), 5);
}

#[test]
fn test_move_item() {
    let mut items = vec!['a', 'b', 'c', 'd'];
    assert_eq!(move_item(&mut items, 2, 0), Some(0));
    assert_eq!(items, ['c', 'a', 'b', 'd']);
    assert_eq!(move_item(&mut items, 0, 4), Some(3));
    assert_eq!(items, ['a', 'b', 'd', 'c']);

    assert_eq!(move_item(&mut items, 1, 1), Some(1));
    assert_eq!(move_item(&mut items, 1, 2), Some(1));
    assert_eq!(items, ['a', 'b', 'd', 'c']);
    assert_eq!(move_item(&mut items, 9, 0), None);
}

fn tagged(paths: &[&Path]) -> TaggedEntries {
    TaggedEntries::new(
        std::sync::Arc::new(fyndyr::file_systems::local::FileSystemLocal::new()),
        paths.iter().map(|path| {
            let metadata = fs::symlink_metadata(path).unwrap();
            FileSystemEntry::from_local(path.to_path_buf(), metadata)
        }),
    )
}

#[test]
fn test_move_job_moves_files_and_folders() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.txt");
    let folder = dir.path().join("photos");
    let target = dir.path().join("target");
    fs::write(&file, "keep").unwrap();
    fs::create_dir_all(folder.join("inner")).unwrap();
    fs::write(folder.join("inner/a.jpg"), "jpg").unwrap();
    fs::create_dir(&target).unwrap();

    let report = tagged(&[&file, &folder])
        .move_into(target.clone())
        .run(&CancelFlag::new(), |_| {});
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(!file.exists() && !folder.exists());
    assert_eq!(
        fs::read_to_string(target.join("notes.txt")).unwrap(),
        "keep"
    );
    assert_eq!(
        fs::read_to_string(target.join("photos/inner/a.jpg")).unwrap(),
        "jpg"
    );
}

#[test]
fn test_move_onto_a_taken_name_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.txt");
    let target = dir.path().join("target");
    fs::write(&file, "moved").unwrap();
    fs::create_dir(&target).unwrap();
    fs::write(target.join("notes.txt"), "already there").unwrap();

    let report = tagged(&[&file])
        .move_into(target.clone())
        .run(&CancelFlag::new(), |_| {});
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(!file.exists());
    assert_eq!(
        fs::read_to_string(target.join("notes.txt")).unwrap(),
        "already there"
    );
    assert_eq!(
        fs::read_to_string(target.join("notes copy.txt")).unwrap(),
        "moved"
    );
}

#[test]
fn test_move_into_itself_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("photos");
    fs::create_dir_all(folder.join("inner")).unwrap();

    let report = tagged(&[&folder])
        .move_into(folder.join("inner"))
        .run(&CancelFlag::new(), |_| {});
    assert_eq!(report.errors.len(), 1);
    assert_eq!(report.errors[0].kind, FsErrorKind::IntoItself);
    assert!(folder.join("inner").is_dir());
}

#[test]
fn test_cancelled_move_moves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.txt");
    let target = dir.path().join("target");
    fs::write(&file, "keep").unwrap();
    fs::create_dir(&target).unwrap();

    let cancel = CancelFlag::new();
    cancel.cancel();
    let report = tagged(&[&file])
        .move_into(target.clone())
        .run(&cancel, |_| {});
    assert!(report.cancelled);
    assert!(file.exists());
    assert!(!target.join("notes.txt").exists());
}

fn model() -> Fyndyr {
    Fyndyr::default()
}

fn file(path: &str) -> FileSystemEntry {
    FileSystemEntry::new(p(path), None)
}

fn active_drag(model: &mut Fyndyr) {
    if let Some(DragState::Pending { payload, .. }) = model.drag_state.take() {
        model.drag_state = Some(DragState::Active {
            payload,
            cursor_position: Point::new(50.0, 50.0),
        });
    }
}

#[test]
fn test_click_on_a_selected_item_selects_only_it_on_release() {
    let mut model = model();
    model.selected_entries = [file("/a/1"), file("/a/2")].into_iter().collect();

    let _ = entry_pressed(file("/a/1"), &mut model);
    assert_eq!(model.selected_entries.len(), 2, "kept for a drag");
    let _ = entry_released(file("/a/1"), &mut model);
    assert_eq!(model.selected_entries.len(), 1);
    assert!(model.selected_entries.contains(&file("/a/1")));
}

#[test]
fn test_dragging_a_selection_keeps_all_of_it() {
    let mut model = model();
    model.selected_entries = [file("/a/1"), file("/a/2")].into_iter().collect();

    let _ = entry_pressed(file("/a/1"), &mut model);
    let Some(DragState::Pending {
        payload: DragPayload::Entries { items },
        ..
    }) = &model.drag_state
    else {
        panic!("no drag");
    };
    assert_eq!(items.entries.len(), 2);
    active_drag(&mut model);

    let _ = entry_released(file("/a/2"), &mut model);
    assert_eq!(model.selected_entries.len(), 2);
    assert!(model.drag_state.is_none());
}

#[test]
fn test_drop_onto_a_dragged_folder_or_its_parent_starts_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("photos");
    fs::create_dir(&folder).unwrap();
    let mut model = model();

    let _ = drop_into(tagged(&[&folder]), folder.clone(), &mut model);
    let _ = drop_into(tagged(&[&folder]), dir.path().to_path_buf(), &mut model);
    assert!(model.jobs.is_empty());
    assert!(model.toasts.items().is_empty());
}

#[test]
fn test_drop_moves_unless_the_copy_key_is_held() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.txt");
    let target = dir.path().join("target");
    fs::write(&file, "").unwrap();
    fs::create_dir(&target).unwrap();
    let mut model = model();

    assert!(!drop_copies(&tagged(&[&file]), &model));
    let _ = drop_into(tagged(&[&file]), target.clone(), &mut model);
    model.active_modifiers = if cfg!(target_os = "macos") {
        Modifiers::ALT
    } else {
        Modifiers::CTRL
    };
    assert!(drop_copies(&tagged(&[&file]), &model));
    let _ = drop_into(tagged(&[&file]), target, &mut model);

    let kinds: Vec<JobKind> = model.jobs.items().iter().map(|job| job.kind).collect();
    assert_eq!(kinds, [JobKind::Move, JobKind::Drop]);
    assert!(model.jobs.items()[0].title.starts_with("Moving"));
}

fn favorite(label: &str) -> FavoriteSidebarItem {
    FavoriteSidebarItem {
        label: label.to_string(),
        icon_unicode: ' ',
        entry: FileSystemEntry::new(p(&format!("/{label}")), None),
    }
}

fn favorites_model() -> Fyndyr {
    let mut model = model();
    model.favorites = vec![favorite("Home"), favorite("Docs"), favorite("Pics")];
    model
}

fn labels(model: &Fyndyr) -> Vec<&str> {
    model.favorites.iter().map(|f| f.label.as_str()).collect()
}

#[test]
fn test_favorite_opens_on_release_not_on_press() {
    let mut model = favorites_model();
    let _ = favorite_pressed(2, &mut model);
    assert_eq!(model.selected_sidebar, SidebarSelection::Favorite(0));
    let _ = favorite_released(2, &mut model);
    assert_eq!(model.selected_sidebar, SidebarSelection::Favorite(2));
    assert_eq!(model.active_entry.path, p("/Pics"));
}

#[test]
fn test_a_click_right_after_a_fast_move_is_still_a_click() {
    let mut model = favorites_model();
    // The pointer's move to the press arrives late
    model.cursor_position = Point::new(90.0, 345.0);
    let _ = favorite_pressed(2, &mut model);
    drag_moved(Point::new(90.0, 237.0), &mut model);
    drag_moved(Point::new(92.0, 239.0), &mut model);
    let _ = favorite_released(2, &mut model);
    assert_eq!(model.selected_sidebar, SidebarSelection::Favorite(2));
}

#[test]
fn test_moving_past_the_threshold_starts_a_drag() {
    let mut model = favorites_model();
    let _ = favorite_pressed(2, &mut model);
    drag_moved(Point::new(90.0, 237.0), &mut model);
    drag_moved(Point::new(90.0, 250.0), &mut model);
    assert!(matches!(model.drag_state, Some(DragState::Active { .. })));
}

#[test]
fn test_dragging_a_favorite_reorders_without_opening_it() {
    let mut model = favorites_model();
    let _ = favorite_pressed(2, &mut model);
    active_drag(&mut model);

    let _ = favorite_drag_moved(0, 2.0, &mut model);
    assert_eq!(model.favorite_drop_index, Some(0));
    let _ = favorite_released(0, &mut model);
    assert_eq!(labels(&model), ["Pics", "Home", "Docs"]);

    assert_eq!(model.selected_sidebar, SidebarSelection::Favorite(1));
    assert_eq!(model.active_entry.path, PathBuf::new());
}

#[test]
fn test_a_pending_drag_released_elsewhere_drops_nothing() {
    let mut model = favorites_model();
    let _ = favorite_pressed(2, &mut model);

    let _ = favorite_released(0, &mut model);
    assert_eq!(labels(&model), ["Home", "Docs", "Pics"]);
    assert_eq!(model.selected_sidebar, SidebarSelection::Favorite(0));
}

#[test]
fn test_dropping_folders_on_the_sidebar_adds_them_where_pointed() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Projects");
    fs::create_dir(&folder).unwrap();
    let mut model = favorites_model();
    model.selected_sidebar = SidebarSelection::Favorite(2);
    model.drag_state = Some(DragState::Active {
        payload: DragPayload::Entries {
            items: tagged(&[&folder]),
        },
        cursor_position: Point::ORIGIN,
    });

    let _ = favorite_drag_moved(1, 25.0, &mut model);
    let _ = favorite_released(1, &mut model);
    assert_eq!(labels(&model), ["Home", "Docs", "Projects", "Pics"]);
    assert_eq!(model.selected_sidebar, SidebarSelection::Favorite(3));
}

#[test]
fn test_the_gap_a_drag_opens_keeps_it_and_takes_the_drop() {
    let mut model = favorites_model();
    let _ = favorite_pressed(2, &mut model);
    active_drag(&mut model);

    let _ = favorite_drag_moved(1, 4.0, &mut model);
    assert_eq!(open_favorite_gap(&model), Some(1));
    // Docs slides down, leaving the pointer in the gap; leaving Docs doesn't close it
    let _ = hover(HoverTarget::Favorite(1), HoverEvent::Exit, &mut model);
    let _ = favorite_gap_hovered(1, &mut model);
    assert_eq!(model.favorite_drop_index, Some(1));
    let _ = favorite_gap_released(1, &mut model);
    assert_eq!(labels(&model), ["Home", "Pics", "Docs"]);
    assert_eq!(open_favorite_gap(&model), None);
}

#[test]
fn test_leaving_the_favorites_closes_the_gap() {
    let mut model = favorites_model();
    let _ = favorite_pressed(0, &mut model);
    active_drag(&mut model);
    let _ = favorite_gap_hovered(3, &mut model);
    assert_eq!(open_favorite_gap(&model), Some(3), "after the last");
    let _ = favorites_drag_exited(&mut model);
    assert_eq!(open_favorite_gap(&model), None);
    assert_eq!(model.favorite_drop_index, None);
}

#[test]
fn test_a_gap_does_nothing_without_a_drag() {
    let mut model = favorites_model();
    let _ = favorite_gap_hovered(1, &mut model);
    let _ = favorite_gap_released(1, &mut model);
    assert_eq!(model.favorite_drop_index, None);
    assert_eq!(labels(&model), ["Home", "Docs", "Pics"]);
}

#[test]
fn test_adding_a_folder_through_the_gap() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Projects");
    fs::create_dir(&folder).unwrap();
    let mut model = favorites_model();
    dragging(&[&folder], &mut model);
    let _ = favorite_gap_hovered(0, &mut model);
    let _ = favorite_gap_released(0, &mut model);
    assert_eq!(labels(&model), ["Projects", "Home", "Docs", "Pics"]);
}

#[test]
fn test_the_gap_above_a_folder_stays_while_dropping_into_it() {
    let (dir, mut model) = folder_model();
    let mut photos = favorite("Photos");
    photos.entry.path = dir.path().join("photos");
    let mut other = favorite("Other");
    other.entry.path = dir.path().join("photos");
    model.favorites = vec![favorite("Home"), photos, other];
    dragging(&[&dir.path().join("notes.txt")], &mut model);

    // Closing the gap would slide Photos up past the pointer, so it stays open, without the line
    let _ = favorite_gap_hovered(1, &mut model);
    let _ = favorite_drag_moved(1, 14.0, &mut model);
    assert_eq!(model.favorite_drop_into, Some(1));
    assert_eq!(model.favorite_drop_index, None);
    assert_eq!(open_favorite_gap(&model), Some(1));

    let _ = favorite_gap_hovered(2, &mut model);
    let _ = favorite_drag_moved(1, 14.0, &mut model);
    assert_eq!(model.favorite_drop_into, Some(1));
    assert_eq!(open_favorite_gap(&model), None);
}

#[test]
fn test_favorite_gap_while_into() {
    assert_eq!(favorite_gap_while_into(Some(2), 2), Some(2));
    assert_eq!(favorite_gap_while_into(Some(3), 2), None);
    assert_eq!(favorite_gap_while_into(None, 2), None);
}

#[test]
fn test_adding_a_favorite_checks_the_path_not_the_label() {
    let mut model = favorites_model();
    let pictures = || {
        FileSystemEntry::new(
            p("/Pictures"),
            Some(PathMetadata {
                is_dir: true,
                ..Default::default()
            }),
        )
    };
    let _ = add_entries_to_sidebar(vec![pictures()], &mut model);
    assert_eq!(model.favorites.len(), 4, "\"Pics\" is not \"Pictures\"");
    let _ = add_entries_to_sidebar(vec![pictures()], &mut model);
    assert_eq!(model.favorites.len(), 4);
}

fn dragging_model() -> Fyndyr {
    let mut model = model();
    let _ = entry_pressed(file("/a/1"), &mut model);
    active_drag(&mut model);
    model
}

fn escape() -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(key::Named::Escape),
        modified_key: Key::Named(key::Named::Escape),
        physical_key: key::Physical::Code(key::Code::Escape),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::empty(),
        text: None,
        repeat: false,
    })
}

#[test]
fn test_escape_cancels_a_drag() {
    let mut model = dragging_model();
    let _ = handle_event(&mut model, escape());
    assert!(model.drag_state.is_none());
}

#[test]
fn test_leaving_the_window_or_losing_focus_cancels_a_drag() {
    for event in [
        Event::Mouse(mouse::Event::CursorLeft),
        Event::Window(window::Event::Unfocused),
    ] {
        let mut model = dragging_model();
        let _ = handle_event(&mut model, event);
        assert!(model.drag_state.is_none());
        assert!(!model.mouse_button_down);
    }
}

#[test]
fn test_release_anywhere_ends_the_press() {
    let mut model = model();
    let _ = entry_pressed(file("/a/1"), &mut model);
    assert!(model.mouse_button_down);
    let _ = handle_event(
        &mut model,
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    );
    assert!(!model.mouse_button_down);
    assert!(model.drag_state.is_none());
    assert!(model.narrow_selection_to.is_none());
}

#[test]
fn test_favorite_middle_drops_into_it_and_edges_insert() {
    let into = |y| favorite_drop(2, y, 28.0, true);
    assert_eq!(into(3.0), FavoriteDrop::Insert(2));
    assert_eq!(into(14.0), FavoriteDrop::Into);
    assert_eq!(into(25.0), FavoriteDrop::Insert(3));

    assert_eq!(favorite_drop(2, 13.0, 28.0, false), FavoriteDrop::Insert(2));
    assert_eq!(favorite_drop(2, 15.0, 28.0, false), FavoriteDrop::Insert(3));
}

#[test]
fn test_autoscroll_near_the_edges_only() {
    assert_eq!(autoscroll_step(200.0, 400.0), None);
    assert!(autoscroll_step(2.0, 400.0).unwrap() < 0.0);
    assert!(autoscroll_step(398.0, 400.0).unwrap() > 0.0);

    assert!(autoscroll_step(2.0, 400.0).unwrap() < autoscroll_step(20.0, 400.0).unwrap());

    assert_eq!(autoscroll_step(2.0, 40.0), None);
}

fn dragging(paths: &[&Path], model: &mut Fyndyr) {
    model.drag_state = Some(DragState::Active {
        payload: DragPayload::Entries {
            items: tagged(paths),
        },
        cursor_position: Point::ORIGIN,
    });
}

/// Returns a folder with "notes.txt", "photos/" and "photos/beach.jpg", shown in the model.
fn folder_model() -> (tempfile::TempDir, Fyndyr) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("notes.txt"), "").unwrap();
    fs::create_dir(dir.path().join("photos")).unwrap();
    fs::write(dir.path().join("photos/beach.jpg"), "").unwrap();
    let mut model = model();
    model.active_entry = FileSystemEntry::new(dir.path().to_path_buf(), None);
    (dir, model)
}

#[test]
fn test_only_folders_that_would_change_take_a_drop() {
    let (dir, mut model) = folder_model();
    let notes = dir.path().join("notes.txt");
    let photos = dir.path().join("photos");
    assert!(!accepts_drop(&photos, &model), "nothing dragged");

    dragging(&[&notes], &mut model);
    assert!(accepts_drop(&photos, &model));
    assert!(!accepts_drop(dir.path(), &model), "already there");

    dragging(&[&photos], &mut model);
    assert!(!accepts_drop(&photos, &model), "onto itself");
    assert!(!accepts_drop(&photos.join("sub"), &model), "into itself");
}

#[test]
fn test_a_file_takes_a_drop_into_its_folder_except_in_search_results() {
    let (dir, mut model) = folder_model();
    let beach = FileSystemEntry::new(dir.path().join("photos/beach.jpg"), None);
    let path = dir.path().join("photos");
    let photos = FileSystemEntry::from_local(path.clone(), fs::symlink_metadata(&path).unwrap());
    assert_eq!(
        entry_drop_folder(&beach, &model),
        Some(dir.path().join("photos"))
    );

    model.search.searched_text = Some("beach".to_string());
    assert_eq!(entry_drop_folder(&beach, &model), None);
    assert_eq!(
        entry_drop_folder(&photos, &model),
        Some(dir.path().join("photos"))
    );
}

#[test]
fn test_list_background_takes_items_from_a_subfolder() {
    let (dir, mut model) = folder_model();
    let beach = dir.path().join("photos/beach.jpg");
    dragging(&[&beach], &mut model);
    model.list_hover = true;
    assert!(list_is_drop_target(&model));

    model.hover_drop_folder = Some(dir.path().join("photos"));
    assert!(!list_is_drop_target(&model));

    model.hover_drop_folder = None;
    let _ = list_released(&mut model);
    assert_eq!(model.jobs.items().len(), 1);
    assert_eq!(model.jobs.items()[0].kind, JobKind::Move);
    assert!(model.drag_state.is_none());
}

#[test]
fn test_list_background_ignores_items_already_in_the_folder() {
    let (dir, mut model) = folder_model();
    dragging(&[&dir.path().join("notes.txt")], &mut model);
    model.list_hover = true;
    assert!(!list_is_drop_target(&model));
    let _ = list_released(&mut model);
    assert!(model.jobs.is_empty());
}

#[test]
fn test_a_folder_row_takes_the_drop_before_the_list() {
    let (dir, mut model) = folder_model();
    dragging(&[&dir.path().join("notes.txt")], &mut model);
    let path = dir.path().join("photos");
    let photos = FileSystemEntry::from_local(path.clone(), fs::symlink_metadata(&path).unwrap());
    // The row gets the release first, then the list around it
    let _ = entry_released(photos, &mut model);
    let _ = list_released(&mut model);
    assert_eq!(model.jobs.items().len(), 1);
    assert!(model.jobs.items()[0].title.contains("photos"));
}

#[test]
fn test_dropping_on_a_path_bar_step_moves_up() {
    let (dir, mut model) = folder_model();
    dragging(&[&dir.path().join("photos/beach.jpg")], &mut model);
    let _ = path_segment_released(dir.path().to_path_buf(), &mut model);
    assert_eq!(model.jobs.items()[0].kind, JobKind::Move);

    let _ = path_segment_released(dir.path().to_path_buf(), &mut model);
    assert_eq!(model.jobs.items().len(), 1);
}

#[test]
fn test_trash_takes_nothing_already_in_it() {
    let mut model = model();
    let trashed = fyndyr::utils::get_os_trash().join("old.txt");
    model.drag_state = Some(DragState::Active {
        payload: DragPayload::Entries {
            items: TaggedEntries::new(
                std::sync::Arc::new(fyndyr::file_systems::local::FileSystemLocal::new()),
                [FileSystemEntry::new(trashed, None)],
            ),
        },
        cursor_position: Point::ORIGIN,
    });
    assert!(!trash_accepts_drop(&model));
    let _ = trash_released(&mut model);
    assert!(model.drag_state.is_some(), "not taken");
}

#[test]
fn test_dropping_into_a_favorites_folder() {
    let (dir, mut model) = folder_model();
    let mut docs = favorite("Docs");
    docs.entry.path = dir.path().join("photos");
    model.favorites = vec![favorite("Home"), docs];
    dragging(&[&dir.path().join("notes.txt")], &mut model);

    let _ = favorite_drag_moved(1, 14.0, &mut model);
    assert_eq!(model.favorite_drop_into, Some(1));
    assert_eq!(model.favorite_drop_index, None);
    let _ = favorite_released(1, &mut model);
    assert_eq!(labels(&model), ["Home", "Docs"], "no favorite added");
    assert_eq!(model.jobs.items()[0].kind, JobKind::Move);
    assert_eq!(model.favorite_drop_into, None);
}

#[test]
fn test_a_favorite_that_cant_take_the_drop_only_inserts() {
    let (dir, mut model) = folder_model();
    let mut here = favorite("Here");
    here.entry.path = dir.path().to_path_buf();
    model.favorites = vec![favorite("Home"), here];

    dragging(&[&dir.path().join("notes.txt")], &mut model);
    let _ = favorite_drag_moved(1, 14.0, &mut model);
    assert_eq!(model.favorite_drop_into, None);
    assert_eq!(model.favorite_drop_index, Some(2));
}

#[test]
fn test_autoscroll_only_while_dragging() {
    let mut model = model();
    model.list_scroll = ScrollWindow {
        scroll_y: 100.0,
        viewport_height: 400.0,
    };
    let _ = list_drag_moved(395.0, &mut model);
    assert_eq!(model.autoscroll, None, "not dragging");

    dragging(&[Path::new("/")], &mut model);
    let _ = list_drag_moved(395.0, &mut model);
    assert!(model.autoscroll.unwrap() > 0.0);
    let _ = list_drag_moved(200.0, &mut model);
    assert_eq!(model.autoscroll, None);

    let _ = list_drag_moved(5.0, &mut model);
    assert!(model.autoscroll.is_some());
    let _ = handle_event(&mut model, escape());
    assert_eq!(model.autoscroll, None, "cancelled with the drag");
}

#[test]
fn test_scrolls_within_the_built_rows_are_not_reported() {
    let pitch = 26.0;
    let built = ScrollWindow {
        scroll_y: 0.0,
        viewport_height: 260.0,
    };
    let to = |scroll_y: f32| ScrollWindow {
        scroll_y,
        viewport_height: 260.0,
    };
    // Built: rows 0..21 (10 in view, 1 partly, 10 below); in view at 5 rows down: 5..16
    assert!(!built.needs_report(&to(5.0 * pitch), 300, pitch, 900.0));

    assert!(built.needs_report(&to(11.0 * pitch), 300, pitch, 900.0));

    let taller = ScrollWindow {
        scroll_y: 0.0,
        viewport_height: 400.0,
    };
    assert!(built.needs_report(&taller, 300, pitch, 900.0));
}
