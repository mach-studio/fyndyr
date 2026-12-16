use futures::StreamExt;
use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::app::view::view;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::message_handlers::paging::paging_target;
use fyndyr::ui::path::path_type::PathType;
use iced::advanced::renderer::{Headless, Settings as RendererSettings, Style};
use iced::advanced::shell::{Bus, Waker};
use iced::advanced::widget::operation::{Outcome, Scrollable};
use iced::advanced::widget::{Id, Operation};
use iced::keyboard::key::{Code, Named, Physical};
use iced::keyboard::{Key, Location, Modifiers};
use iced::{event, mouse, Color, Event, Point, Rectangle, Size, Task, Vector};
use iced_runtime::user_interface::{Cache, UserInterface};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::Once;

/// The window size Fyndyr opens at.
const DEFAULT_WINDOW: Size = Size::new(1440.0, 900.0);

static DATA_HOME: Once = Once::new();

/// Returns a folder of item-01.txt … item-70.txt, like the review's QA folder.
fn qa_folder() -> tempfile::TempDir {
    let tmp = env!("CARGO_TARGET_TMPDIR");
    DATA_HOME.call_once(|| {
        let data = Path::new(tmp).join("real-keyboard-paging-data");
        fs::create_dir_all(&data).unwrap();
        std::env::set_var("XDG_DATA_HOME", data);
    });
    let dir = tempfile::tempdir_in(tmp).unwrap();
    for i in 1..=70 {
        fs::write(dir.path().join(format!("item-{i:02}.txt")), "text").unwrap();
    }
    dir
}

fn name(entry: &FileSystemEntry) -> String {
    entry
        .path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

struct App {
    model: Fyndyr,
    size: Size,
    renderer: iced::Renderer,
    cache: Cache,
    operations: Vec<Box<dyn Operation>>,
}

impl App {
    fn open(dir: &Path, path_type: PathType, size: Size) -> Self {
        let renderer = futures::executor::block_on(<iced::Renderer as Headless>::new(
            RendererSettings::default(),
            Some("software"),
        ))
        .unwrap();
        let model = Fyndyr {
            window_size: size,
            path_type,
            ..Fyndyr::default()
        };
        let mut app = App {
            model,
            size,
            renderer,
            cache: Cache::new(),
            operations: Vec::new(),
        };
        app.send(Message::OpenPath {
            path: dir.to_path_buf(),
        });
        app.frame(&[], mouse::Cursor::Unavailable);
        app
    }

    /// Handles a message and everything its tasks produce.
    fn send(&mut self, message: Message) {
        let mut queue = vec![message];
        while let Some(message) = queue.pop() {
            let task = update(&mut self.model, message);
            let mut next = Vec::new();
            run(task, &mut next, &mut self.operations);
            queue.extend(next.into_iter().rev());
        }
    }

    /// Runs one frame: pending operations, then `events`.
    fn frame(&mut self, events: &[Event], cursor: mouse::Cursor) {
        let cache = std::mem::take(&mut self.cache);
        let mut ui = UserInterface::build(view(&self.model), self.size, cache, &mut self.renderer);
        for mut operation in std::mem::take(&mut self.operations) {
            loop {
                ui.operate(&self.renderer, operation.as_mut());
                match operation.finish() {
                    Outcome::Chain(next) => operation = next,
                    _ => break,
                }
            }
        }
        let mut all = events.to_vec();
        all.push(Event::Window(iced::window::Event::RedrawRequested(
            std::time::Instant::now(),
        )));
        let mut bus = Bus::new();
        let (_, statuses) = ui.update(
            &iced::window::Headless,
            &Waker::noop(),
            &all,
            cursor,
            &mut self.renderer,
            &mut bus,
        );
        let theme = self.model.settings.theme();
        let style = Style {
            text_color: Color::WHITE,
        };
        ui.draw(&mut self.renderer, &theme, &style, cursor);
        self.cache = ui.into_cache();
        for message in bus.into_iter().collect::<Vec<Message>>() {
            self.send(message);
        }
        for (event, status) in all.into_iter().zip(statuses) {
            if status == event::Status::Ignored {
                self.send(Message::Event { event });
            }
        }
        if !self.operations.is_empty() {
            self.frame(&[], cursor);
        }
    }

    fn mouse(&mut self, at: Point, button: mouse::Button) {
        let cursor = mouse::Cursor::Available(at);
        self.frame(
            &[Event::Mouse(mouse::Event::CursorMoved { position: at })],
            cursor,
        );
        self.frame(&[Event::Mouse(mouse::Event::ButtonPressed(button))], cursor);
        self.frame(
            &[Event::Mouse(mouse::Event::ButtonReleased(button))],
            cursor,
        );
    }

    fn click(&mut self, at: Point) {
        self.mouse(at, mouse::Button::Left);
    }

    /// Returns the row at the top of the view, including one partly scrolled out.
    fn top_row(&mut self) -> String {
        let mut pressed = None;
        let _ = self.find(60..240, 300..301, 2, |message| match message {
            Message::EntryPressed { entry } => {
                pressed.get_or_insert_with(|| name(entry));
                true
            }
            _ => false,
        });
        pressed.expect("a row at the top")
    }

    fn row(&mut self, file: &str) -> Point {
        let bottom = self.size.height as i32 - 40;
        self.find(
            60..bottom,
            300..301,
            3,
            |message| matches!(message, Message::EntryPressed { entry } if name(entry) == file),
        )
        .unwrap_or_else(|| panic!("{file} is shown"))
    }

    /// Turns the mouse wheel over `at`, then lets the smooth scroll settle.
    fn wheel(&mut self, at: Point, lines: f32) {
        let cursor = mouse::Cursor::Available(at);
        self.frame(
            &[Event::Mouse(mouse::Event::CursorMoved { position: at })],
            cursor,
        );
        self.frame(
            &[Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x: 0.0, y: -lines },
            })],
            cursor,
        );
        for _ in 0..60 {
            std::thread::sleep(std::time::Duration::from_millis(16));
            self.frame(&[], cursor);
        }
    }

    fn key(&mut self, key: Key, code: Code, modifiers: Modifiers) {
        let cursor = mouse::Cursor::Available(self.model.cursor_position);
        let keyboard = |event| Event::Keyboard(event);
        self.frame(
            &[
                keyboard(iced::keyboard::Event::ModifiersChanged(modifiers)),
                keyboard(iced::keyboard::Event::KeyPressed {
                    modified_key: key.clone(),
                    key: key.clone(),
                    physical_key: Physical::Code(code),
                    location: Location::Standard,
                    modifiers,
                    text: None,
                    repeat: false,
                }),
                keyboard(iced::keyboard::Event::KeyReleased {
                    modified_key: key.clone(),
                    key,
                    physical_key: Physical::Code(code),
                    location: Location::Standard,
                    modifiers,
                }),
                keyboard(iced::keyboard::Event::ModifiersChanged(Modifiers::empty())),
            ],
            cursor,
        );
    }

    fn named(&mut self, named: Named, code: Code, modifiers: Modifiers) {
        self.key(Key::Named(named), code, modifiers);
    }

    /// Returns the first point, scanning down then across, where a left click would send a message matching `wanted`.
    /// Probing clicks aren't handled, and the next real click is later than a double-click.
    fn find(
        &mut self,
        ys: std::ops::Range<i32>,
        xs: std::ops::Range<i32>,
        step: usize,
        mut wanted: impl FnMut(&Message) -> bool,
    ) -> Option<Point> {
        let mut found = None;
        'scan: for x in xs.step_by(step) {
            for y in ys.clone().step_by(step) {
                let at = Point::new(x as f32, y as f32);
                let cache = std::mem::take(&mut self.cache);
                let mut ui =
                    UserInterface::build(view(&self.model), self.size, cache, &mut self.renderer);
                let mut bus = Bus::new();
                let _ = ui.update(
                    &iced::window::Headless,
                    &Waker::noop(),
                    &[
                        Event::Mouse(mouse::Event::CursorMoved { position: at }),
                        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                    ],
                    mouse::Cursor::Available(at),
                    &mut self.renderer,
                    &mut bus,
                );
                self.cache = ui.into_cache();
                if bus.into_iter().any(|message: Message| wanted(&message)) {
                    found = Some(at);
                    break 'scan;
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
        found
    }

    fn selected(&self) -> HashSet<String> {
        self.model.selected_entries.iter().map(name).collect()
    }

    /// Returns how far the scrollable `id` is scrolled down.
    fn offset(&mut self, id: &Id) -> f32 {
        struct Offset<'a>(&'a Id, Option<f32>);
        impl Operation for Offset<'_> {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self)
            }
            fn scrollable(
                &mut self,
                id: Option<&Id>,
                _bounds: Rectangle,
                _content: Size,
                translation: Vector,
                _state: &mut dyn Scrollable,
            ) {
                if id == Some(self.0) {
                    self.1 = Some(translation.y);
                }
            }
        }
        let mut ui = UserInterface::build(
            view(&self.model),
            self.size,
            std::mem::take(&mut self.cache),
            &mut self.renderer,
        );
        let mut offset = Offset(id, None);
        ui.operate(&self.renderer, &mut offset);
        self.cache = ui.into_cache();
        offset.1.expect("scrollable shown")
    }
}

fn run(task: Task<Message>, messages: &mut Vec<Message>, operations: &mut Vec<Box<dyn Operation>>) {
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return;
    };
    futures::executor::block_on(async {
        while let Some(action) = stream.next().await {
            match action {
                iced_runtime::Action::Output(message) => messages.push(message),
                iced_runtime::Action::Widget(operation) => operations.push(operation),
                _ => {}
            }
        }
    });
}

fn paging_view(dir: &Path, path_type: PathType, size: Size) -> (App, Id) {
    let app = App::open(dir, path_type, size);
    let (id, _) = paging_target(&app.model).expect("a view to page");
    (app, id)
}

fn press(app: &mut App, key: Named) {
    let code = match key {
        Named::PageDown => Code::PageDown,
        Named::PageUp => Code::PageUp,
        Named::Home => Code::Home,
        _ => Code::End,
    };
    app.named(key, code, Modifiers::empty());
}

/// Runs the review's key sequence, keeping the offset after each key.
fn qa_sequence(app: &mut App, id: &Id) -> Vec<f32> {
    [
        Named::PageDown,
        Named::PageDown,
        Named::PageUp,
        Named::End,
        Named::Home,
    ]
    .into_iter()
    .map(|key| {
        press(app, key);
        app.offset(id)
    })
    .collect()
}

/// Returns the expected offsets: a screenful each way, never past either end.
fn expected_qa(page: f32, bottom: f32) -> Vec<f32> {
    let first = page.min(bottom);
    let second = (first + page).min(bottom);
    vec![first, second, (second - page).max(0.0), bottom, 0.0]
}

/// Returns the bottom offset of the scrollable `id`.
fn bottom_of(app: &mut App, id: &Id) -> f32 {
    press(app, Named::End);
    let bottom = app.offset(id);
    press(app, Named::Home);
    assert_eq!(app.offset(id), 0.0);
    bottom
}

#[test]
fn the_review_sequence_pages_the_list_at_the_default_window_size() {
    let dir = qa_folder();
    let (mut app, id) = paging_view(dir.path(), PathType::List, DEFAULT_WINDOW);
    let a = app.row("item-01.txt");
    app.click(a);
    let page = app.model.list_scroll.viewport_height;
    let bottom = bottom_of(&mut app, &id);
    assert!(
        page < bottom && bottom < 2.0 * page,
        "70 rows are under two screens"
    );

    let mut tops = Vec::new();
    for key in [
        Named::PageDown,
        Named::PageDown,
        Named::PageUp,
        Named::End,
        Named::Home,
    ] {
        press(&mut app, key);
        tops.push((app.offset(&id), app.top_row()));
    }
    let offsets: Vec<f32> = tops.iter().map(|(offset, _)| *offset).collect();
    assert_eq!(offsets, expected_qa(page, bottom));
    // Top rows after each key. The review saw these one key late.
    let rows: Vec<&str> = tops.iter().map(|(_, row)| row.as_str()).collect();
    assert_eq!(
        rows,
        [
            "item-29.txt",
            "item-42.txt",
            "item-14.txt",
            "item-42.txt",
            "item-01.txt"
        ]
    );
    assert_eq!(app.selected(), HashSet::from(["item-01.txt".to_string()]));
}

#[test]
fn page_down_after_the_wheel_goes_on_from_where_the_wheel_left_the_list() {
    let dir = qa_folder();
    for i in 0..100 {
        fs::write(dir.path().join(format!("more-{i:03}.txt")), "text").unwrap();
    }
    let (mut app, id) = paging_view(dir.path(), PathType::List, DEFAULT_WINDOW);
    let page = app.model.list_scroll.viewport_height;
    app.wheel(Point::new(500.0, 400.0), 3.0);
    let wheeled = app.offset(&id);
    assert!(
        wheeled > 0.0 && wheeled < page,
        "the wheel scrolled some rows"
    );

    press(&mut app, Named::PageDown);
    assert_eq!(app.offset(&id), wheeled + page);
    press(&mut app, Named::PageUp);
    assert_eq!(app.offset(&id), wheeled);
    press(&mut app, Named::PageUp);
    assert_eq!(app.offset(&id), 0.0, "Page Up stops at the top");

    app.wheel(Point::new(500.0, 400.0), 6.0);
    let wheeled = app.offset(&id);
    press(&mut app, Named::PageDown);
    press(&mut app, Named::PageDown);
    assert_eq!(app.offset(&id), wheeled + 2.0 * page);
}

#[test]
fn page_keys_move_a_screenful_at_any_window_height() {
    let dir = qa_folder();
    for i in 0..130 {
        fs::write(dir.path().join(format!("more-{i:03}.txt")), "text").unwrap();
    }
    let mut pages = Vec::new();
    for height in [480.0, 700.0, 900.0, 1200.0] {
        let (mut app, id) = paging_view(dir.path(), PathType::List, Size::new(1100.0, height));
        let page = app.model.list_scroll.viewport_height;
        assert!(
            page > 0.0 && page < height,
            "{height}: the list reported its height"
        );
        let bottom = bottom_of(&mut app, &id);
        assert_eq!(
            qa_sequence(&mut app, &id),
            expected_qa(page, bottom),
            "{height}"
        );
        pages.push(page);
    }
    assert!(
        pages.windows(2).all(|pair| pair[0] < pair[1]),
        "taller windows page further"
    );
}

#[test]
fn the_review_sequence_pages_the_icon_grid() {
    let dir = qa_folder();
    let (mut app, id) = paging_view(dir.path(), PathType::Icon, DEFAULT_WINDOW);
    let bottom = bottom_of(&mut app, &id);
    assert!(bottom > 0.0, "70 icons run past the window");
    press(&mut app, Named::PageDown);
    let page = app.offset(&id);
    assert!(
        page > 0.0 && page < bottom,
        "a screenful is less than the grid"
    );
    press(&mut app, Named::Home);
    assert_eq!(qa_sequence(&mut app, &id), expected_qa(page, bottom));
}

#[test]
fn the_review_sequence_pages_the_column_view() {
    let dir = qa_folder();
    let (mut app, id) = paging_view(dir.path(), PathType::Column, DEFAULT_WINDOW);
    let bottom = bottom_of(&mut app, &id);
    assert!(bottom > 0.0, "70 rows run past the window");
    press(&mut app, Named::PageDown);
    let page = app.offset(&id);
    assert!(page > 0.0 && page <= bottom);
    press(&mut app, Named::Home);
    assert_eq!(qa_sequence(&mut app, &id), expected_qa(page, bottom));
}
