mod common;
use fyndyr::app::message::*;
use fyndyr::app::model::*;
use fyndyr::app::update::*;
use fyndyr::file_systems::entry::*;
use fyndyr::message_handlers::entry::*;
use fyndyr::services::rename_state::*;
use fyndyr::services::rename_target::*;
use fyndyr::ui::events::*;
use fyndyr::ui::shared::click_away::*;
use fyndyr::ui::sidebar::selection::*;
use iced::advanced::layout::Limits;
use iced::advanced::renderer::{Headless, Settings as RendererSettings};
use iced::advanced::shell::{Bus, Waker};
use iced::advanced::widget::Tree;
use iced::advanced::Widget;
use iced::advanced::{Layout, Shell};
use iced::keyboard;
use iced::mouse::{self, Button, Cursor, ScrollDelta};
use iced::widget::{button, column, scrollable, space, text_input};
use iced::Widget as _;
use iced::{touch, Element, Event, Point, Rectangle, Size, Theme};
use std::fs;
use std::path::Path;
use std::sync::Once;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    ClickedAway,
    Other,
    Typed(String),
}

const WINDOW: Size = Size::new(400.0, 400.0);

/// Returns a button above a 100-high scrolled area with `above` of space before the rename field,
/// using the software renderer (iced's `()` renderer isn't available in `--release`).
struct Window<'a> {
    root: Element<'a, Msg, Theme, iced::Renderer>,
    tree: Tree,
    renderer: iced::Renderer,
}

impl<'a> Window<'a> {
    fn new(above: f32, armed: bool) -> Self {
        let content: Element<'a, Msg, Theme, iced::Renderer> = column![
            button("Other").on_press(Msg::Other).height(40).width(200),
            scrollable(column![
                space().height(above),
                text_input("", "draft")
                    .id(RENAME_FIELD_ID)
                    .on_input(Msg::Typed)
                    .width(200),
                space().height(400),
            ])
            .smooth_scroll(false)
            .height(100),
        ]
        .boxed();
        let mut root: Element<'a, Msg, Theme, iced::Renderer> =
            click_away(content, RENAME_FIELD_ID, armed.then_some(Msg::ClickedAway)).boxed();
        let renderer = futures::executor::block_on(<iced::Renderer as Headless>::new(
            RendererSettings::default(),
            Some("software"),
        ))
        .expect("a software renderer");
        let mut tree = Tree::empty();
        tree.diff(&mut root);
        root.layout(&mut tree, &renderer, &Limits::new(Size::ZERO, WINDOW));
        Self {
            root,
            tree,
            renderer,
        }
    }

    fn send(&mut self, event: Event, at: Point) -> Vec<Msg> {
        self.send_with(event, Cursor::Available(at))
    }

    fn send_with(&mut self, event: Event, cursor: Cursor) -> Vec<Msg> {
        let mut bus = Bus::new();
        let window = iced::window::Headless;
        {
            let mut shell = Shell::new(&window, Waker::noop(), &mut bus);
            let layout = Layout::new(self.tree.size);
            self.root.update(
                &mut self.tree,
                &event,
                layout,
                cursor,
                &self.renderer,
                &mut shell,
                &Rectangle::with_size(WINDOW),
            );
        }
        self.root.layout(
            &mut self.tree,
            &self.renderer,
            &Limits::new(Size::ZERO, WINDOW),
        );
        bus.drain().map(|(message, _)| message).collect()
    }

    fn field(&mut self) -> Option<Rectangle> {
        let layout = Layout::new(self.tree.size);
        shown_bounds(
            &mut self.root,
            &mut self.tree,
            layout,
            &self.renderer,
            &Rectangle::with_size(WINDOW),
            &RENAME_FIELD_ID.into(),
        )
    }
}

fn press() -> Event {
    Event::Mouse(mouse::Event::ButtonPressed(Button::Left))
}

fn release() -> Event {
    Event::Mouse(mouse::Event::ButtonReleased(Button::Left))
}

fn centre(bounds: Rectangle) -> Point {
    bounds.center()
}

#[test]
fn test_a_click_in_the_field_does_not_commit() {
    let mut window = Window::new(10.0, true);
    let field = window.field().expect("the field is shown");
    assert!(field.y >= 40.0, "the field is under the button: {field:?}");
    let messages = window.send(press(), centre(field));
    assert!(!messages.contains(&Msg::ClickedAway), "{messages:?}");
}

#[test]
fn test_a_click_on_something_else_commits_before_it_is_handled() {
    let mut window = Window::new(10.0, true);
    // A button acts on release, after the press has committed
    let on_button = Point::new(100.0, 20.0);
    let mut messages = window.send(press(), on_button);
    messages.extend(window.send(release(), on_button));
    assert_eq!(messages, [Msg::ClickedAway, Msg::Other]);
}

#[test]
fn test_a_click_on_empty_space_commits() {
    let mut window = Window::new(10.0, true);
    assert_eq!(
        window.send(press(), Point::new(350.0, 300.0)),
        [Msg::ClickedAway]
    );
}

#[test]
fn test_right_and_middle_clicks_and_taps_away_commit_too() {
    let mut window = Window::new(10.0, true);
    let away = Point::new(350.0, 300.0);
    for button in [Button::Right, Button::Middle] {
        let event = Event::Mouse(mouse::Event::ButtonPressed(button));
        assert_eq!(window.send(event, away), [Msg::ClickedAway]);
    }
    let tap = Event::Touch(touch::Event::FingerPressed {
        id: touch::Finger(0),
        position: away,
    });
    assert_eq!(window.send(tap, away), [Msg::ClickedAway]);
}

#[test]
fn test_nothing_is_sent_when_not_renaming() {
    let mut window = Window::new(10.0, false);
    let on_button = Point::new(100.0, 20.0);
    assert_eq!(window.send(press(), on_button), []);
    assert_eq!(window.send(release(), on_button), [Msg::Other]);
    assert_eq!(window.send(press(), Point::new(350.0, 300.0)), []);
}

#[test]
fn test_moving_releasing_scrolling_and_typing_do_not_commit() {
    let mut window = Window::new(10.0, true);
    let away = Point::new(350.0, 300.0);
    let events = [
        Event::Mouse(mouse::Event::CursorMoved { position: away }),
        Event::Mouse(mouse::Event::ButtonReleased(Button::Left)),
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: ScrollDelta::Lines { x: 0.0, y: -1.0 },
        }),
        Event::Mouse(mouse::Event::CursorLeft),
        Event::Keyboard(keyboard::Event::ModifiersChanged(
            keyboard::Modifiers::SHIFT,
        )),
        Event::Window(iced::window::Event::Unfocused),
    ];
    for event in events {
        let messages = window.send(event.clone(), away);
        assert!(
            !messages.contains(&Msg::ClickedAway),
            "{event:?} gave {messages:?}"
        );
    }
}

#[test]
fn test_a_press_with_no_pointer_position_does_not_commit() {
    let mut window = Window::new(10.0, true);
    assert_eq!(window.send_with(press(), Cursor::Unavailable), []);
}

#[test]
fn test_the_field_is_found_where_it_is_scrolled_to() {
    let mut window = Window::new(60.0, true);
    let before = window.field().expect("the field is shown");

    let over = Point::new(100.0, 60.0);
    window.send(
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: ScrollDelta::Pixels { x: 0.0, y: -30.0 },
        }),
        over,
    );
    let later = iced::time::Instant::now() + std::time::Duration::from_secs(2);
    window.send(
        Event::Window(iced::window::Event::RedrawRequested(later)),
        over,
    );
    let after = window.field().expect("the field is still shown");
    assert!(
        after.y < before.y,
        "scrolling moved the field up: {before:?} → {after:?}"
    );

    let in_field = Point::new(after.x + 5.0, after.y + 2.0);
    assert!(!window.send(press(), in_field).contains(&Msg::ClickedAway));
    let old_bottom = Point::new(before.x + 5.0, before.y + before.height - 1.0);
    if old_bottom.y > after.y + after.height {
        assert!(window.send(press(), old_bottom).contains(&Msg::ClickedAway));
    }
}

#[test]
fn test_a_field_scrolled_out_of_sight_is_away_from_every_click() {
    let mut window = Window::new(300.0, true);
    assert_eq!(window.field(), None);
    assert!(window
        .send(press(), Point::new(100.0, 60.0))
        .contains(&Msg::ClickedAway));
}

#[test]
fn test_is_away() {
    let field = Rectangle::new(Point::new(10.0, 10.0), Size::new(100.0, 20.0));
    assert!(!is_away(Point::new(50.0, 20.0), Some(field)));
    assert!(is_away(Point::new(5.0, 20.0), Some(field)));
    assert!(is_away(Point::new(50.0, 40.0), Some(field)));
    assert!(is_away(Point::new(50.0, 20.0), None));
}

fn model_at(path: &Path) -> Fyndyr {
    static DATA_HOME: Once = Once::new();
    DATA_HOME.call_once(|| std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR")));
    Fyndyr {
        selected_sidebar: SidebarSelection::Favorite(0),
        active_entry: FileSystemEntry::new(path.to_path_buf(), None),
        ..Default::default()
    }
}

fn renaming(dir: &Path, name: &str, typed: &str) -> Fyndyr {
    let mut model = model_at(dir);
    let _ = start_rename(RenameTarget::Path(dir.join(name)), &mut model);
    let _ = rename_changed(typed.into(), &mut model);
    model
}

fn key(named: keyboard::key::Named) -> iced::Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: keyboard::Key::Named(named),
        modified_key: keyboard::Key::Named(named),
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    })
}

#[test]
fn test_clicking_away_renames_the_item() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("draft.txt"), "x").unwrap();
    let mut model = renaming(dir.path(), "draft.txt", "final.txt");
    let task = update(&mut model, Message::CommitRename);
    common::finish_task(&mut model, task);
    assert!(model.rename_state.is_none());
    assert!(dir.path().join("final.txt").exists());
    assert!(!dir.path().join("draft.txt").exists());
}

#[test]
fn test_clicking_away_never_replaces_an_item_already_there() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.txt"), "a").unwrap();
    fs::write(dir.path().join("b.txt"), "b").unwrap();
    let mut model = renaming(dir.path(), "a.txt", "b.txt");
    let task = update(&mut model, Message::CommitRename);
    common::finish_task(&mut model, task);

    assert!(model.rename_state.is_none());
    assert_eq!(fs::read_to_string(dir.path().join("a.txt")).unwrap(), "a");
    assert_eq!(fs::read_to_string(dir.path().join("b.txt")).unwrap(), "b");
}

#[test]
fn test_clicking_away_with_an_empty_or_invalid_name_keeps_the_item() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("keep.txt"), "k").unwrap();
    for typed in ["", "a/b"] {
        let mut model = renaming(dir.path(), "keep.txt", typed);
        let task = update(&mut model, Message::CommitRename);
        common::finish_task(&mut model, task);
        assert!(model.rename_state.is_none());
        assert!(dir.path().join("keep.txt").exists(), "after {typed:?}");
    }
}

#[test]
fn test_clicking_away_without_a_change_does_nothing() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("same.txt"), "s").unwrap();
    let mut model = renaming(dir.path(), "same.txt", "same.txt");
    let task = update(&mut model, Message::CommitRename);
    common::finish_task(&mut model, task);
    assert!(model.rename_state.is_none());
    assert!(dir.path().join("same.txt").exists());

    let task = update(&mut model, Message::CommitRename);
    common::finish_task(&mut model, task);
    assert!(dir.path().join("same.txt").exists());
}

#[test]
fn test_escape_still_cancels_and_the_window_losing_focus_does_not_commit() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("stay.txt"), "s").unwrap();
    let mut model = renaming(dir.path(), "stay.txt", "gone.txt");
    let _ = handle_event(&mut model, Event::Window(iced::window::Event::Unfocused));
    assert!(model.rename_state.is_some(), "still renaming");
    let _ = handle_event(&mut model, key(keyboard::key::Named::Escape));
    let _ = update(&mut model, Message::CancelRename);
    assert!(model.rename_state.is_none());
    assert!(dir.path().join("stay.txt").exists());
    assert!(!dir.path().join("gone.txt").exists());
}
