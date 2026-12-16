//! All model databases are in memory; filesystem actions use temporary fixtures.
mod common;

use fyndyr::app::model::Fyndyr;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::file_systems::metadata::PathMetadata;
use fyndyr::file_systems::tagged_entries::TaggedEntries;
use fyndyr::message_handlers::columns::{
    self, column_scrolled, pane_geometry, reveal_index, strip_scrolled,
};
use fyndyr::message_handlers::drop::dragged_items;
use fyndyr::services::drag_and_drop::{payload::DragPayload, state::DragState};
use fyndyr::services::rename_state::RenameState;
use fyndyr::services::rename_target::RenameTarget;
use fyndyr::services::search::query::SearchMode;
use fyndyr::ui::path::column::content::{column_reveal_offset, column_rows};
use fyndyr::ui::path::column::directory_column::DirectoryColumn;
use fyndyr::ui::path::path_type::PathType;
use fyndyr::ui::selection::{handle_navigation, NavigationDirection};
use fyndyr::ui::table::rows::ScrollWindow;
use iced::{Point, Size};
use std::fs;
use std::path::PathBuf;

fn entry(path: impl Into<PathBuf>, directory: bool) -> FileSystemEntry {
    FileSystemEntry::new(
        path.into(),
        Some(PathMetadata {
            is_dir: directory,
            permissions: 0o700,
            ..Default::default()
        }),
    )
}

fn model(panes: usize, count: usize) -> Fyndyr {
    let mut model = Fyndyr {
        path_type: PathType::Column,
        window_size: Size::new(1000.0, 800.0),
        directory_columns: (0..panes)
            .map(|pane| {
                let path = PathBuf::from(format!("/fixture/column-{pane}"));
                DirectoryColumn {
                    entries: (0..count)
                        .map(|index| entry(path.join(format!("item-{index:05}.bin")), false))
                        .collect(),
                    path,
                    scroll: ScrollWindow {
                        scroll_y: 0.0,
                        viewport_height: 500.0,
                    },
                    ..Default::default()
                }
            })
            .collect(),
        ..Default::default()
    };
    model.column_strip.viewport_width = 500.0;
    if let Some(column) = model.directory_columns.first() {
        model.active_entry = entry(column.path.clone(), true);
    }
    model
}

#[test]
fn each_ten_thousand_entry_column_builds_only_nearby_rows() {
    for offset in [0.0, 10000.0, 100000.0, f32::MAX] {
        let window = ScrollWindow {
            scroll_y: offset,
            viewport_height: 500.0,
        };
        let rows = column_rows(&window, 10000, 800.0);
        assert!(rows.start < rows.end && rows.end <= 10000);
        assert!(rows.len() < 100);
    }
    assert_eq!(column_rows(&ScrollWindow::default(), 0, 800.0), 0..0);
    let old = ScrollWindow {
        scroll_y: 100000.0,
        viewport_height: 500.0,
    };
    assert_eq!(column_rows(&old, 1, 800.0), 0..1);
}

#[test]
fn row_reveal_reaches_both_ends_and_clamps_when_a_column_shrinks() {
    let window = ScrollWindow {
        scroll_y: 0.0,
        viewport_height: 500.0,
    };
    let (offset, maximum) = column_reveal_offset(&window, 9999, 10000, 800.0);
    assert!(offset > 0.0 && offset <= maximum);
    let window = ScrollWindow {
        scroll_y: offset,
        ..window
    };
    assert!(column_rows(&window, 10000, 800.0).contains(&9999));
    assert_eq!(column_reveal_offset(&window, 0, 1, 800.0), (0.0, 0.0));
}

#[test]
fn directory_columns_keep_independent_scroll_windows() {
    let mut model = model(2, 10000);
    let id = model.directory_columns[0].scroll_id.clone();
    let next = ScrollWindow {
        scroll_y: 50000.0,
        viewport_height: 500.0,
    };
    let _ = column_scrolled(id, next, &mut model);
    assert_eq!(model.directory_columns[0].scroll, next);
    assert_eq!(model.directory_columns[1].scroll.scroll_y, 0.0);
    assert_eq!(model.search.column_scroll, ScrollWindow::default());
    assert_eq!(model.icon_scroll, ScrollWindow::default());
}

#[test]
fn replacing_a_column_at_the_same_path_rejects_its_old_reports() {
    let mut model = model(1, 10000);
    let old = model.directory_columns[0].scroll_id.clone();
    let path = model.directory_columns[0].path.clone();
    model.directory_columns[0] = DirectoryColumn {
        path,
        ..Default::default()
    };
    assert_ne!(old, model.directory_columns[0].scroll_id);
    let _ = column_scrolled(
        old,
        ScrollWindow {
            scroll_y: 99999.0,
            viewport_height: 200.0,
        },
        &mut model,
    );
    assert_eq!(model.directory_columns[0].scroll, ScrollWindow::default());
}

#[test]
fn arrows_reveal_rows_far_beyond_the_initial_render_window() {
    let mut model = model(1, 10000);
    for _ in 0..200 {
        let _ = handle_navigation(&mut model, NavigationDirection::Down, false, false);
    }
    let column = &model.directory_columns[0];
    let index = column
        .entries
        .iter()
        .position(|entry| model.selected_entries.contains(entry))
        .unwrap();
    assert!(index > 100);
    assert!(column_rows(&column.scroll, 10000, 800.0).contains(&index));
    assert!(column.scroll.scroll_y > 0.0);
    assert_eq!(
        model.preview_column.as_ref().unwrap().path,
        column.entries[index].path
    );
}

#[test]
fn shift_ranges_span_evicted_rows_without_selecting_filtered_items() {
    let mut model = model(1, 1000);
    model.settings.show_hidden_files = false;
    model.settings.show_readonly_files = false;
    let hidden = entry("/fixture/column-0/.hidden.bin", false);
    let mut readonly = entry("/fixture/column-0/readonly.bin", false);
    readonly.metadata.as_mut().unwrap().permissions = 0o444;
    model.directory_columns[0].entries.insert(5, hidden.clone());
    model.directory_columns[0]
        .entries
        .insert(8, readonly.clone());
    let first = model.directory_columns[0].entries[0].clone();
    model.selected_entries.insert(first.clone());
    model.anchor_entry = Some(first);
    for _ in 0..120 {
        let _ = handle_navigation(&mut model, NavigationDirection::Down, false, true);
    }
    assert_eq!(model.selected_entries.len(), 121);
    assert!(!model.selected_entries.contains(&hidden));
    assert!(!model.selected_entries.contains(&readonly));
    assert!(model.directory_columns[0].scroll.scroll_y > 0.0);
    assert!(model.preview_column.is_none());
}

#[test]
fn horizontal_reveal_keeps_the_target_pane_in_the_strip_viewport() {
    let mut model = model(4, 1);
    let (start, end, _) = pane_geometry(3, &model).unwrap();
    let _ = columns::reveal_pane(3, &mut model);
    assert!(model.column_strip.offset > 0.0);
    assert!(start >= model.column_strip.offset - 0.01);
    assert!(end <= model.column_strip.offset + model.column_strip.viewport_width + 0.01);
    let _ = columns::reveal_pane(0, &mut model);
    assert_eq!(model.column_strip.offset, 0.0);
}

#[test]
fn left_closes_the_child_and_reveals_the_parent_selection() {
    let mut model = model(2, 10000);
    let child = model.directory_columns[1].path.clone();
    model.directory_columns[0].entries = vec![entry(child.clone(), true)];
    model.directory_columns[0].selected = Some(child.clone());
    let selected = model.directory_columns[1].entries[9999].clone();
    model.anchor_entry = Some(selected.clone());
    model.selected_entries.insert(selected);
    model.column_strip.offset = 500.0;
    let _ = handle_navigation(&mut model, NavigationDirection::Left, false, false);
    assert_eq!(model.directory_columns.len(), 1);
    assert_eq!(model.anchor_entry.as_ref().unwrap().path, child);
    assert_eq!(model.selected_entries.len(), 1);
    assert_eq!(model.column_strip.offset, 0.0);
}

#[test]
fn right_opens_a_child_selects_its_first_visible_row_and_updates_preview() {
    let temporary = tempfile::tempdir().unwrap();
    let child = temporary.path().join("child");
    fs::create_dir(&child).unwrap();
    fs::write(child.join(".hidden.bin"), b"hidden").unwrap();
    fs::write(child.join("visible.bin"), b"visible").unwrap();
    let mut model = model(1, 0);
    model.settings.show_hidden_files = false;
    model.directory_columns[0].path = temporary.path().to_path_buf();
    model.directory_columns[0].entries = vec![entry(child.clone(), true)];
    model.active_entry = entry(temporary.path().to_path_buf(), true);
    model.anchor_entry = Some(entry(child.clone(), true));
    model.selected_entries.insert(entry(child.clone(), true));
    let task = handle_navigation(&mut model, NavigationDirection::Right, false, false);
    common::finish_task(&mut model, task);
    assert_eq!(model.directory_columns.len(), 2);
    assert_eq!(
        model.anchor_entry.as_ref().unwrap().path,
        child.join("visible.bin")
    );
    assert_eq!(
        model.preview_column.as_ref().unwrap().path,
        child.join("visible.bin")
    );
    assert_eq!(model.directory_columns[1].scroll.scroll_y, 0.0);
}

#[test]
fn search_column_has_its_own_window_and_rejects_old_query_reports() {
    let mut model = model(1, 10000);
    model.search.text = "item".into();
    model.search.choose(SearchMode::Name);
    model.search.results = model.directory_columns[0].entries.clone();
    model.search.column_scroll.viewport_height = 500.0;
    let old = model.search.column_results_id.clone();
    let _ = handle_navigation(&mut model, NavigationDirection::Up, false, false);
    assert!(model.search.column_scroll.scroll_y > 0.0);
    assert_eq!(model.directory_columns[0].scroll.scroll_y, 0.0);
    model.search.restart(PathBuf::from("/fixture"));
    let _ = column_scrolled(
        old,
        ScrollWindow {
            scroll_y: 10000.0,
            viewport_height: 200.0,
        },
        &mut model,
    );
    assert_eq!(model.search.column_scroll, ScrollWindow::default());
}

#[test]
fn shrinking_a_viewport_reveals_the_selected_row_with_its_new_height() {
    let mut model = model(1, 10000);
    model.anchor_entry = Some(model.directory_columns[0].entries[9000].clone());
    let id = model.directory_columns[0].scroll_id.clone();
    let _ = reveal_index(id.clone(), 9000, 10000, &mut model);
    let before = model.directory_columns[0].scroll.scroll_y;
    let _ = column_scrolled(
        id,
        ScrollWindow {
            scroll_y: before,
            viewport_height: 200.0,
        },
        &mut model,
    );
    let next = model.directory_columns[0].scroll;
    assert!(next.scroll_y > before);
    assert_eq!(
        column_reveal_offset(&next, 9000, 10000, 800.0).0,
        next.scroll_y
    );
}

#[test]
fn rename_text_survives_eviction_and_focus_returns_when_the_row_reappears() {
    let mut model = model(1, 10000);
    let id = model.directory_columns[0].scroll_id.clone();
    model.rename_state = Some(RenameState {
        target: RenameTarget::Path(model.directory_columns[0].entries[0].path.clone()),
        text: "typed so far".into(),
    });
    let task = column_scrolled(
        id.clone(),
        ScrollWindow {
            scroll_y: 100000.0,
            viewport_height: 500.0,
        },
        &mut model,
    );
    assert!(iced_runtime::task::into_stream(task).is_none());
    assert_eq!(model.rename_state.as_ref().unwrap().text, "typed so far");
    let task = column_scrolled(
        id,
        ScrollWindow {
            scroll_y: 0.0,
            viewport_height: 500.0,
        },
        &mut model,
    );
    assert!(iced_runtime::task::into_stream(task).is_some());
    assert_eq!(model.rename_state.as_ref().unwrap().text, "typed so far");
}

#[test]
fn scrolling_preserves_multi_selection_and_its_drag_payload_without_preview_reads() {
    let mut model = model(1, 10000);
    let first = model.directory_columns[0].entries[0].clone();
    let second = model.directory_columns[0].entries[1].clone();
    model.selected_entries.extend([first.clone(), second]);
    model.anchor_entry = Some(first.clone());
    let _ = columns::entry_pressed(0, first, &mut model);
    let Some(DragState::Pending { payload, .. }) = model.drag_state.take() else {
        panic!("missing drag")
    };
    model.drag_state = Some(DragState::Active {
        payload,
        cursor_position: Point::new(0.0, 0.0),
    });
    let id = model.directory_columns[0].scroll_id.clone();
    let task = column_scrolled(
        id.clone(),
        ScrollWindow {
            scroll_y: 100000.0,
            viewport_height: 500.0,
        },
        &mut model,
    );
    assert!(iced_runtime::task::into_stream(task).is_none());
    assert_eq!(model.selected_entries.len(), 2);
    assert_eq!(dragged_items(&model).unwrap().entries.len(), 2);
    let _ = columns::drag_moved(id.clone(), Some(499.0), &mut model);
    assert!(model.autoscroll.is_some_and(|step| step > 0.0));
    let _ = columns::drag_moved(id, None, &mut model);
    assert!(model.autoscroll.is_none());
}

#[test]
fn background_drop_targets_the_column_under_the_pointer_not_the_deepest_folder() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("target");
    let deep = root.join("deep");
    fs::create_dir_all(&deep).unwrap();
    let source = temporary.path().join("payload.bin");
    fs::write(&source, b"payload").unwrap();
    let mut model = model(2, 0);
    model.active_entry = entry(root.clone(), true);
    model.directory_columns[0].path = root.clone();
    model.directory_columns[1].path = deep.clone();
    model.drag_state = Some(DragState::Active {
        payload: DragPayload::Entries {
            items: TaggedEntries::new(model.file_system.clone(), [entry(source, false)]),
        },
        cursor_position: Point::new(0.0, 0.0),
    });
    let id = model.directory_columns[0].scroll_id.clone();
    let task = columns::released(id, &mut model);
    common::finish_task(&mut model, task);
    assert_eq!(fs::read(root.join("payload.bin")).unwrap(), b"payload");
    assert!(!deep.join("payload.bin").exists());
}

#[test]
fn stale_column_drop_and_autoscroll_targets_cannot_affect_replacement_columns() {
    let mut model = model(1, 1);
    let old = model.directory_columns[0].scroll_id.clone();
    let selected = model.directory_columns[0].entries[0].clone();
    model.directory_columns[0] = DirectoryColumn {
        path: PathBuf::from("/new-fixture"),
        ..Default::default()
    };
    model.drag_state = Some(DragState::Active {
        payload: DragPayload::Entries {
            items: TaggedEntries::new(model.file_system.clone(), [selected]),
        },
        cursor_position: Point::new(0.0, 0.0),
    });
    let _ = columns::released(old.clone(), &mut model);
    assert!(model.jobs.is_empty());
    model.autoscroll_column = Some(old);
    model.autoscroll = Some(10.0);
    let _ = columns::autoscroll(10.0, &mut model);
    assert!(model.autoscroll.is_none());
    assert!(model.autoscroll_column.is_none());
}

#[test]
fn column_widths_remain_intact_and_old_strip_reports_are_ignored() {
    let mut model = model(2, 1);
    model.directory_columns[0].width = 220.0;
    model.directory_columns[1].width = 500.0;
    let old = model.column_strip.id.clone();
    model.column_strip = Default::default();
    let _ = strip_scrolled(old, 300.0, 300.0, &mut model);
    assert_eq!(model.column_strip.offset, 0.0);
    assert_eq!(model.directory_columns[0].width, 220.0);
    assert_eq!(model.directory_columns[1].width, 500.0);
}

#[test]
fn browsing_trash_columns_does_not_enable_dragging_or_mutating_jobs() {
    let mut model = model(1, 1);
    model.selected_sidebar = fyndyr::ui::sidebar::selection::SidebarSelection::Trash;
    let selected = model.directory_columns[0].entries[0].clone();
    let _ = columns::entry_pressed(0, selected, &mut model);
    assert!(model.drag_state.is_none());
    assert!(model.jobs.is_empty());
    assert_eq!(model.shutdown.pending_mutations(), 0);
}

#[test]
fn leaving_columns_keeps_the_deepest_folder_as_the_display_and_write_target() {
    let temporary = tempfile::tempdir().unwrap();
    let deep = temporary.path().join("deep");
    fs::create_dir(&deep).unwrap();
    let mut model = model(2, 0);
    model.active_entry = entry(temporary.path().to_path_buf(), true);
    model.directory_columns[0].path = temporary.path().to_path_buf();
    model.directory_columns[1].path = deep.clone();
    let task =
        fyndyr::message_handlers::navigation::toggle_favorite_type(PathType::List, &mut model);
    common::finish_task(&mut model, task);
    assert_eq!(model.active_entry.path, deep);
    assert_eq!(model.operation_folder(), deep.as_path());
    assert!(model
        .directory_columns
        .iter()
        .all(|column| column.path == deep));
}
