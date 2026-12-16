//! Geometry and interaction checks use in-memory models and synthetic paths.
use fyndyr::app::model::Fyndyr;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::file_systems::metadata::PathMetadata;
use fyndyr::file_systems::tagged_entries::TaggedEntries;
use fyndyr::message_handlers::drop::{dragged_items, list_drag_moved};
use fyndyr::message_handlers::window::{
    reveal_icon_index, set_icon_size, table_scrolled, window_resized,
};
use fyndyr::services::drag_and_drop::payload::DragPayload;
use fyndyr::services::drag_and_drop::state::DragState;
use fyndyr::services::rename_state::RenameState;
use fyndyr::services::rename_target::RenameTarget;
use fyndyr::services::search::query::SearchMode;
use fyndyr::ui::path::icon::content::{
    icon_columns, icon_entry_range, icon_reveal_offset, icon_rows,
};
use fyndyr::ui::path::icon::size::IconSize;
use fyndyr::ui::path::path_type::PathType;
use fyndyr::ui::selection::{handle_navigation, NavigationDirection};
use fyndyr::ui::table::rows::{ScrollWindow, ScrolledTable};
use iced::{Point, Size};
use std::path::PathBuf;

fn model(count: usize) -> Fyndyr {
    Fyndyr {
        path_type: PathType::Icon,
        window_size: Size::new(1280.0, 800.0),
        icon_scroll: ScrollWindow {
            scroll_y: 0.0,
            viewport_height: 500.0,
        },
        file_system_entries: (0..count)
            .map(|index| entry(format!("/fixture/item-{index:05}")))
            .collect(),
        ..Default::default()
    }
}

fn entry(path: impl Into<PathBuf>) -> FileSystemEntry {
    FileSystemEntry::new(path.into(), None)
}

#[test]
fn ten_thousand_entries_build_only_a_bounded_window_at_every_size() {
    let mut model = model(10000);
    for size in IconSize::ALL {
        model.icon_size = size;
        for scroll_y in [0.0, 10000.0, 100000.0, f32::MAX] {
            let window = ScrollWindow {
                scroll_y,
                viewport_height: 500.0,
            };
            let built = icon_entry_range(&window, 10000, &model);
            assert!(built.start < built.end);
            assert!(built.end <= 10000);
            assert!(
                built.len() < 400,
                "{size:?}: built {} of 10000 entries",
                built.len()
            );
        }
    }
}

#[test]
fn empty_partial_and_shrunken_grids_keep_valid_ranges() {
    let model = model(10000);
    assert_eq!(icon_entry_range(&model.icon_scroll, 0, &model), 0..0);
    let columns = icon_columns(&model);
    let count = columns * 3 + 1;
    let old = ScrollWindow {
        scroll_y: 1000000.0,
        viewport_height: 100.0,
    };
    let built = icon_entry_range(&old, count, &model);
    assert_eq!(built.end, count);
    assert!(built.contains(&(count - 1)));
    assert_eq!(icon_entry_range(&old, 1, &model), 0..1);
}

#[test]
fn reveal_reaches_last_and_first_rows_without_scrolling_past_the_end() {
    let model = model(10000);
    let (bottom, maximum) = icon_reveal_offset(&model.icon_scroll, 9999, 10000, &model);
    assert!(bottom > 0.0 && bottom <= maximum);
    let scrolled = ScrollWindow {
        scroll_y: bottom,
        ..model.icon_scroll
    };
    assert!(icon_entry_range(&scrolled, 10000, &model).contains(&9999));
    let (top, _) = icon_reveal_offset(&scrolled, 0, 10000, &model);
    assert!(top < bottom);
    assert!(icon_entry_range(
        &ScrollWindow {
            scroll_y: top,
            ..scrolled
        },
        10000,
        &model
    )
    .contains(&0));
}

#[test]
fn arrow_navigation_reveals_targets_beyond_the_initial_render_window() {
    let mut model = model(10000);
    let first = icon_entry_range(&model.icon_scroll, 10000, &model);
    model.anchor_entry = Some(model.file_system_entries[0].clone());
    model
        .selected_entries
        .insert(model.file_system_entries[0].clone());
    for _ in 0..50 {
        let _ = handle_navigation(&mut model, NavigationDirection::Down, false, false);
    }
    let index = model
        .file_system_entries
        .iter()
        .position(|item| model.selected_entries.contains(item))
        .unwrap();
    assert!(!first.contains(&index));
    assert!(icon_entry_range(&model.icon_scroll, 10000, &model).contains(&index));
    assert!(model.icon_scroll.scroll_y > 0.0);
    assert_eq!(model.selected_entries.len(), 1);
}

#[test]
fn first_arrow_selects_an_end_instead_of_skipping_an_unselected_row() {
    let mut model = model(10000);
    let _ = handle_navigation(&mut model, NavigationDirection::Down, false, false);
    assert!(model
        .selected_entries
        .contains(&model.file_system_entries[0]));
    model.selected_entries.clear();
    model.anchor_entry = None;
    let _ = handle_navigation(&mut model, NavigationDirection::Up, false, false);
    assert!(model
        .selected_entries
        .contains(&model.file_system_entries[9999]));
    assert!(model.icon_scroll.scroll_y > 0.0);
}

#[test]
fn shift_selection_spans_offscreen_items_but_omits_filtered_entries() {
    let mut model = model(1000);
    model.settings.show_hidden_files = false;
    model.settings.show_readonly_files = false;
    let hidden = entry("/fixture/.hidden");
    let readonly = FileSystemEntry::new(
        PathBuf::from("/fixture/readonly"),
        Some(PathMetadata {
            permissions: 0o444,
            ..Default::default()
        }),
    );
    model.file_system_entries.insert(5, hidden.clone());
    model.file_system_entries.insert(7, readonly.clone());
    model.anchor_entry = Some(model.file_system_entries[0].clone());
    model
        .selected_entries
        .insert(model.file_system_entries[0].clone());
    for _ in 0..30 {
        let _ = handle_navigation(&mut model, NavigationDirection::Down, false, true);
    }
    assert!(model.selected_entries.len() > 50);
    assert!(!model.selected_entries.contains(&hidden));
    assert!(!model.selected_entries.contains(&readonly));
    assert!(model
        .selected_entries
        .contains(&model.file_system_entries[0]));
    assert!(model.icon_scroll.scroll_y > 0.0);
}

#[test]
fn folder_search_and_list_scroll_windows_are_independent() {
    let mut model = model(10000);
    let folder = model.icon_scroll;
    let report = ScrollWindow {
        scroll_y: 20000.0,
        viewport_height: 450.0,
    };
    let _ = table_scrolled(ScrolledTable::IconSearchResults, report, &mut model);
    assert_eq!(model.search.icon_scroll, report);
    assert_eq!(model.icon_scroll, folder);
    assert_eq!(model.search.scroll, ScrollWindow::default());
    assert_eq!(model.list_scroll, ScrollWindow::default());
    let _ = table_scrolled(ScrolledTable::IconEntries, report, &mut model);
    assert_eq!(model.icon_scroll, report);
    assert_eq!(model.search.icon_scroll, report);
    assert_eq!(model.list_scroll, ScrollWindow::default());
}

#[test]
fn keyboard_navigation_in_search_reveals_the_result_grid() {
    let mut model = model(10000);
    model.search.text = "item".into();
    assert!(model.search.choose(SearchMode::Name));
    model.search.results = model.file_system_entries.clone();
    model.search.icon_scroll.viewport_height = 300.0;
    let _ = handle_navigation(&mut model, NavigationDirection::Up, false, false);
    assert!(model.search.icon_scroll.scroll_y > 0.0);
    assert_eq!(model.icon_scroll.scroll_y, 0.0);
    assert!(model.selected_entries.contains(&model.search.results[9999]));
    model.search.restart(PathBuf::from("/fixture"));
    assert_eq!(model.search.icon_scroll.scroll_y, 0.0);
}

#[test]
fn resizing_and_zooming_reveal_selection_with_the_new_column_count() {
    let mut model = model(10000);
    let chosen = model.file_system_entries[9000].clone();
    model.anchor_entry = Some(chosen.clone());
    model.selected_entries.insert(chosen.clone());
    let _ = set_icon_size(IconSize::ExtraLarge, &mut model);
    assert!(icon_entry_range(&model.icon_scroll, 10000, &model).contains(&9000));
    let _ = window_resized(Size::new(700.0, 650.0), &mut model);
    assert!(icon_entry_range(&model.icon_scroll, 10000, &model).contains(&9000));
    assert!(model.selected_entries.contains(&chosen));
}

#[test]
fn scrolling_keeps_offscreen_selection_and_drag_payload_without_preview_work() {
    let mut model = model(10000);
    let chosen = model.file_system_entries[0].clone();
    model.selected_entries.insert(chosen.clone());
    model.drag_state = Some(DragState::Active {
        payload: DragPayload::Entries {
            items: TaggedEntries::new(model.file_system.clone(), [chosen.clone()]),
        },
        cursor_position: Point::new(20.0, 20.0),
    });
    for index in 1..30 {
        let task = table_scrolled(
            ScrolledTable::IconEntries,
            ScrollWindow {
                scroll_y: index as f32 * 1000.0,
                viewport_height: 500.0,
            },
            &mut model,
        );
        assert!(
            iced_runtime::task::into_stream(task).is_none(),
            "scrolling must not schedule thumbnail reads"
        );
    }
    assert!(model.selected_entries.contains(&chosen));
    assert_eq!(dragged_items(&model).unwrap().paths(), [chosen.path]);
    // The grid's own height, not an unreported list height, controls edge scrolling
    let _ = list_drag_moved(499.0, &mut model);
    assert!(model.autoscroll.is_some_and(|step| step > 0.0));
}

#[test]
fn a_rename_survives_eviction_and_refocuses_only_when_its_row_is_built() {
    let mut model = model(10000);
    let chosen = model.file_system_entries[0].path.clone();
    model.rename_state = Some(RenameState {
        target: RenameTarget::Path(chosen),
        text: "still typing".into(),
    });
    let far = ScrollWindow {
        scroll_y: 100000.0,
        viewport_height: 500.0,
    };
    assert!(iced_runtime::task::into_stream(table_scrolled(
        ScrolledTable::IconEntries,
        far,
        &mut model
    ))
    .is_none());
    assert_eq!(model.rename_state.as_ref().unwrap().text, "still typing");
    let near = ScrollWindow {
        scroll_y: 0.0,
        viewport_height: 500.0,
    };
    assert!(iced_runtime::task::into_stream(table_scrolled(
        ScrolledTable::IconEntries,
        near,
        &mut model
    ))
    .is_some());
    assert_eq!(model.rename_state.as_ref().unwrap().text, "still typing");
}

#[test]
fn revealing_within_the_view_leaves_the_same_offset_and_no_selection_change() {
    let mut model = model(10000);
    let initial = model.selected_entries.clone();
    let _ = reveal_icon_index(0, 10000, &mut model);
    assert_eq!(model.icon_scroll.scroll_y, 0.0);
    assert_eq!(model.selected_entries, initial);
    let rows = icon_rows(&model.icon_scroll, 10000, &model);
    assert_eq!(rows.start, 0);
}

#[test]
fn a_new_folder_resets_the_grid_offset_along_with_the_list() {
    let directory = tempfile::tempdir().unwrap();
    let mut model = model(0);
    model.active_entry = entry(directory.path().to_path_buf());
    model.listed_folder = Some(PathBuf::from("/previous-fixture"));
    model.icon_scroll.scroll_y = 100000.0;
    model.list_scroll.scroll_y = 20000.0;
    let _ = fyndyr::message_handlers::listing::refresh_directory(&mut model);
    assert_eq!(model.icon_scroll, ScrollWindow::default());
    assert_eq!(model.list_scroll, ScrollWindow::default());
}

#[test]
fn a_smaller_reported_viewport_keeps_the_selected_tile_fully_visible() {
    let mut model = model(10000);
    model.anchor_entry = Some(model.file_system_entries[9000].clone());
    model
        .selected_entries
        .insert(model.file_system_entries[9000].clone());
    let _ = reveal_icon_index(9000, 10000, &mut model);
    let before = model.icon_scroll.scroll_y;
    let _ = table_scrolled(
        ScrolledTable::IconEntries,
        ScrollWindow {
            scroll_y: before,
            viewport_height: 200.0,
        },
        &mut model,
    );
    assert!(model.icon_scroll.scroll_y > before);
    let (required, _) = icon_reveal_offset(&model.icon_scroll, 9000, 10000, &model);
    assert_eq!(required, model.icon_scroll.scroll_y);
}

#[test]
fn switching_view_types_does_not_reinterpret_list_offsets_as_icon_offsets() {
    let mut model = model(1000);
    model.icon_scroll.scroll_y = 50000.0;
    model.list_scroll.scroll_y = 5000.0;
    let _ = fyndyr::message_handlers::navigation::toggle_favorite_type(PathType::List, &mut model);
    assert_eq!(model.list_scroll, ScrollWindow::default());
    assert_eq!(model.icon_scroll.scroll_y, 50000.0);
    let _ = fyndyr::message_handlers::navigation::toggle_favorite_type(PathType::Icon, &mut model);
    assert_eq!(model.icon_scroll, ScrollWindow::default());
}
