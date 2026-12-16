use futures::StreamExt;
use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::services::persistence::database::schema::Schema;
use fyndyr::services::persistence::layout::{remember_layout, restore_layout, UiLayout};
use fyndyr::ui::context_menu::item::ContextMenuItem;
use fyndyr::ui::context_menu::target::ContextMenuTarget;
use fyndyr::ui::path::list::content::list_column_widths;
use fyndyr::ui::path::list::sort_column::EntriesSortColumn;
use fyndyr::ui::path::path_type::PathType;
use fyndyr::ui::table::column::TableColumn;
use iced::mouse::Button::Left;
use iced::mouse::Event::{ButtonReleased, CursorMoved};
use iced::Event::Mouse;
use iced::{Point, Size, Task};
use std::fs;
use std::path::Path;

const NAME: EntriesSortColumn = EntriesSortColumn::Name;

fn mouse_to(model: &mut Fyndyr, x: f32) {
    let _ = update(
        model,
        Message::Event {
            event: Mouse(CursorMoved {
                position: Point::new(x, 10.0),
            }),
        },
    );
}

fn mouse_up(model: &mut Fyndyr) {
    let _ = update(
        model,
        Message::Event {
            event: Mouse(ButtonReleased(Left)),
        },
    );
}

/// Presses the Name divider at `x`, drags it by `by`, and releases.
fn drag_name_divider(model: &mut Fyndyr, x: f32, by: f32) {
    mouse_to(model, x);
    let _ = update(model, Message::StartListColumnResize { column: NAME });
    mouse_to(model, x + by);
}

fn window(width: f32) -> Fyndyr {
    Fyndyr {
        path_type: PathType::List,
        window_size: Size::new(width, 700.0),
        ..Fyndyr::default()
    }
}

fn drawn_name(model: &Fyndyr) -> f32 {
    list_column_widths(model).width(NAME)
}

#[test]
fn dragging_the_name_divider_resizes_name_in_a_wide_window() {
    let mut model = window(1440.0);
    let before = drawn_name(&model);
    drag_name_divider(&mut model, 600.0, -130.0);
    assert_eq!(drawn_name(&model), before - 130.0);
    drag_name_divider(&mut model, 470.0, 0.0);
    mouse_to(&mut model, 600.0);
    mouse_up(&mut model);
    assert_eq!(drawn_name(&model), before);
    assert!(!model.list_column_widths.is_resizing());
}

#[test]
fn a_narrow_window_drag_starts_from_the_drawn_width_and_shows() {
    // At 860 px the kept 700 px Name is drawn narrower to keep Kind readable.
    // Before Patch 96 the drag changed the kept width but not the drawn one.
    let mut model = window(860.0);
    let kept = model.list_column_widths.width(NAME);
    let drawn = drawn_name(&model);
    assert!(drawn < kept, "the kept Name width is drawn narrower");

    drag_name_divider(&mut model, 300.0, 130.0);
    assert_eq!(drawn_name(&model), drawn + 130.0, "Name grows as dragged");

    let widths = list_column_widths(&model);
    assert_eq!(
        widths.width(EntriesSortColumn::DateModified),
        model
            .list_column_widths
            .width(EntriesSortColumn::DateModified)
    );

    mouse_to(&mut model, 300.0 + 60.0);
    assert_eq!(drawn_name(&model), drawn + 60.0, "and shrinks back");
    mouse_up(&mut model);
    assert_eq!(model.list_column_widths.width(NAME), drawn + 60.0);
}

#[test]
fn a_narrow_window_drag_never_goes_below_the_name_minimum() {
    let mut model = window(860.0);
    drag_name_divider(&mut model, 300.0, -400.0);
    mouse_up(&mut model);
    assert_eq!(drawn_name(&model), NAME.width_limits().min);
}

#[test]
fn narrowing_the_window_after_a_drag_gives_back_only_what_was_lost() {
    let mut model = window(1440.0);
    drag_name_divider(&mut model, 600.0, 200.0);
    mouse_up(&mut model);
    let chosen = drawn_name(&model);
    // Window shrinks by 100: Name gives back at most 100 px so Kind stays above its minimum
    model.window_size = Size::new(1340.0, 700.0);
    let after = drawn_name(&model);
    assert!(
        after < chosen && after >= chosen - 100.0,
        "{after} vs {chosen}"
    );

    model.window_size = Size::new(1440.0, 700.0);
    assert_eq!(drawn_name(&model), chosen);
}

#[test]
fn the_dragged_widths_are_kept_in_fyndyr_db() {
    let data = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let db = data.path().join("fyndyr.db");
    let start = |db: &Path| {
        let mut model = Fyndyr {
            schema: Schema::open(db).unwrap(),
            window_size: Size::new(860.0, 700.0),
            ..window(860.0)
        };
        let _ = restore_layout(home.path(), Some(home.path().to_path_buf()), &mut model);
        model.window_size = Size::new(860.0, 700.0);
        model
    };
    let mut model = start(&db);
    let drawn = drawn_name(&model);
    drag_name_divider(&mut model, 300.0, 130.0);
    mouse_up(&mut model);
    remember_layout(&mut model);
    let layout = UiLayout::of(&model);
    assert_eq!(layout.list_column_widths[0], drawn + 130.0);
    assert!(layout.list_columns_sized_for.is_some());

    let restarted = start(&db);
    assert_eq!(restarted.list_column_widths.width(NAME), drawn + 130.0);
    assert_eq!(
        drawn_name(&restarted),
        drawn + 130.0,
        "the next session draws the width chosen"
    );
}

fn outputs(task: Task<Message>) -> Vec<Message> {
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

fn actions(items: &[ContextMenuItem]) -> Vec<Message> {
    items
        .iter()
        .flat_map(|item| match item {
            ContextMenuItem::Action {
                action, enabled, ..
            } if *enabled => vec![(**action).clone()],
            ContextMenuItem::SubMenu { items, .. } => actions(items),
            _ => Vec::new(),
        })
        .collect()
}

#[test]
fn open_from_the_context_menu_closes_it_and_opens_the_folder() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("Projects");
    fs::create_dir(&folder).unwrap();
    let entry = FileSystemEntry::from_local(folder.clone(), fs::metadata(&folder).unwrap());
    let mut model = Fyndyr {
        active_entry: FileSystemEntry::from_local(
            home.path().to_path_buf(),
            fs::metadata(home.path()).unwrap(),
        ),
        ..window(1440.0)
    };
    let _ = update(
        &mut model,
        Message::OpenContextMenu {
            target: ContextMenuTarget::Entry(entry),
        },
    );
    let menu = model.context_menu_state.clone().expect("the menu is open");
    let open = actions(&menu.items)
        .into_iter()
        .find(|message| matches!(message, Message::OpenEntry { .. }))
        .expect("the menu has Open");

    let task = update(
        &mut model,
        Message::ContextMenuAction {
            action: Box::new(open),
        },
    );
    assert!(
        model.context_menu_state.is_none(),
        "choosing Open closes the menu"
    );
    let next = outputs(task);
    assert!(matches!(next.as_slice(), [Message::OpenEntry { .. }]));
    for message in next {
        let _ = update(&mut model, message);
    }
    assert_eq!(model.active_entry.path, folder);
    assert!(model.context_menu_state.is_none());
}

#[test]
fn every_context_menu_item_closes_the_menu() {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("notes.txt");
    fs::write(&file, "x").unwrap();
    let entry = FileSystemEntry::from_local(file.clone(), fs::metadata(&file).unwrap());
    let targets = [
        ContextMenuTarget::Entry(entry.clone()),
        ContextMenuTarget::Background(entry),
    ];
    for target in targets {
        let mut model = window(1440.0);
        let _ = update(&mut model, Message::OpenContextMenu { target });
        let menu = model.context_menu_state.clone().expect("the menu is open");
        for action in actions(&menu.items) {
            model.context_menu_state = Some(menu.clone());
            let _ = update(
                &mut model,
                Message::ContextMenuAction {
                    action: Box::new(action.clone()),
                },
            );
            assert!(
                model.context_menu_state.is_none(),
                "{action:?} left the menu open"
            );
        }
    }
}
