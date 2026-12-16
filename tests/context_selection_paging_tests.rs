use futures::StreamExt;
use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::app::view::view;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::message_handlers::paging::{paging_target, PageScroll};
use fyndyr::ui::context_menu::item::ContextMenuItem;
use fyndyr::ui::context_menu::target::ContextMenuTarget;
use fyndyr::ui::events::trashes_on_plain_delete;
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
use std::path::{Path, PathBuf};
use std::sync::Once;

const WINDOW: Size = Size::new(1100.0, 700.0);

static DATA_HOME: Once = Once::new();

/// Keeps Trash and fyndyr.db in the test's data dir, with fixtures on the same file system.
fn sandbox() -> tempfile::TempDir {
    let tmp = env!("CARGO_TARGET_TMPDIR");
    DATA_HOME.call_once(|| {
        let data = Path::new(tmp).join("context-selection-paging-data");
        fs::create_dir_all(&data).unwrap();
        std::env::set_var("XDG_DATA_HOME", data);
    });
    let dir = tempfile::tempdir_in(tmp).unwrap();
    for i in 0..60 {
        fs::write(dir.path().join(format!("file-{i:02}.txt")), "text").unwrap();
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
    renderer: iced::Renderer,
    cache: Cache,
    operations: Vec<Box<dyn Operation>>,
}

impl App {
    fn open(dir: &Path, path_type: PathType) -> Self {
        let renderer = futures::executor::block_on(<iced::Renderer as Headless>::new(
            RendererSettings::default(),
            Some("software"),
        ))
        .unwrap();
        let model = Fyndyr {
            window_size: WINDOW,
            path_type,
            ..Fyndyr::default()
        };
        let mut app = App {
            model,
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
        let mut ui = UserInterface::build(view(&self.model), WINDOW, cache, &mut self.renderer);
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

    fn right_click(&mut self, at: Point) {
        self.mouse(at, mouse::Button::Right);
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
        wanted: impl Fn(&Message) -> bool,
    ) -> Option<Point> {
        let mut found = None;
        'scan: for x in xs.step_by(step) {
            for y in ys.clone().step_by(step) {
                let at = Point::new(x as f32, y as f32);
                let cache = std::mem::take(&mut self.cache);
                let mut ui =
                    UserInterface::build(view(&self.model), WINDOW, cache, &mut self.renderer);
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

    fn row(&mut self, file: &str) -> Point {
        self.find(
            60..690,
            300..301,
            3,
            |message| matches!(message, Message::EntryPressed { entry } if name(entry) == file),
        )
        .unwrap_or_else(|| panic!("{file} is shown"))
    }

    fn view_button(&mut self, mode: PathType) -> Point {
        self.find(
            6..44,
            300..1100,
            3,
            |message| matches!(message, Message::TogglePathType { mode: m } if *m == mode),
        )
        .expect("view button")
    }

    fn selected(&self) -> HashSet<String> {
        self.model.selected_entries.iter().map(name).collect()
    }

    /// Chooses the menu item whose label starts with `label`.
    fn choose(&mut self, label: &str) {
        let menu = self.model.context_menu_state.as_ref().expect("menu open");
        let action = menu
            .items
            .iter()
            .find_map(|item| match item {
                ContextMenuItem::Action {
                    label: l, action, ..
                } if l.starts_with(label) => Some(action.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{label} in the menu"));
        self.send(Message::ContextMenuAction { action });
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
            WINDOW,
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

fn exists(dir: &Path, file: &str) -> bool {
    dir.join(file).exists()
}

fn names(files: &[&str]) -> HashSet<String> {
    files.iter().map(|file| file.to_string()).collect()
}

#[test]
fn right_click_outside_the_selection_trashes_only_the_item_clicked() {
    let dir = sandbox();
    let mut app = App::open(dir.path(), PathType::List);
    let a = app.row("file-02.txt");
    app.click(a);
    assert_eq!(app.selected(), names(&["file-02.txt"]));

    let b = app.row("file-05.txt");
    app.right_click(b);
    assert_eq!(app.selected(), names(&["file-05.txt"]));
    assert_eq!(
        app.model.anchor_entry.as_ref().map(name).as_deref(),
        Some("file-05.txt")
    );
    app.choose("Move to Trash");

    assert!(exists(dir.path(), "file-02.txt"), "A stays");
    assert!(!exists(dir.path(), "file-05.txt"), "B is trashed");
}

#[test]
fn right_click_with_nothing_selected_copies_and_duplicates_the_item_clicked() {
    let dir = sandbox();
    let mut app = App::open(dir.path(), PathType::List);
    assert!(app.model.selected_entries.is_empty());
    let b = app.row("file-07.txt");
    app.right_click(b);
    app.choose("Copy");
    let copied: Vec<PathBuf> = app.model.clipboard.as_ref().expect("copied").paths();
    assert_eq!(copied, vec![dir.path().join("file-07.txt")]);

    let c = app.row("file-08.txt");
    app.right_click(c);
    app.choose("Duplicate");
    assert!(exists(dir.path(), "file-08 copy.txt"));
    assert!(!exists(dir.path(), "file-07 copy.txt"));
}

#[test]
fn right_click_inside_a_selection_keeps_all_of_it() {
    let dir = sandbox();
    let mut app = App::open(dir.path(), PathType::List);
    for file in ["file-03.txt", "file-04.txt"] {
        let entry = FileSystemEntry::new(dir.path().join(file), None);
        app.model.selected_entries.insert(entry);
    }
    let b = app.row("file-04.txt");
    app.right_click(b);
    assert_eq!(app.selected(), names(&["file-03.txt", "file-04.txt"]));
    app.choose("Copy");
    assert_eq!(app.model.clipboard.as_ref().unwrap().paths().len(), 2);
}

#[test]
fn right_click_in_the_column_view_selects_without_opening() {
    let dir = sandbox();
    fs::create_dir(dir.path().join("Folder")).unwrap();
    let mut app = App::open(dir.path(), PathType::Column);
    let columns = app.model.directory_columns.len();
    let a = FileSystemEntry::new(dir.path().join("file-01.txt"), None);
    app.model.selected_entries = HashSet::from([a]);
    let folder = FileSystemEntry::new(dir.path().join("Folder"), None);
    app.send(Message::OpenContextMenu {
        target: ContextMenuTarget::Entry(folder),
    });
    assert_eq!(app.selected(), names(&["Folder"]));
    assert_eq!(app.model.directory_columns.len(), columns, "nothing opened");
    app.choose("Move to Trash");
    assert!(exists(dir.path(), "file-01.txt"));
    assert!(!exists(dir.path(), "Folder"));
}

fn paging_view(dir: &Path, path_type: PathType) -> (App, Id) {
    let app = App::open(dir, path_type);
    let (id, _) = paging_target(&app.model).expect("a view to page");
    (app, id)
}

#[test]
fn page_keys_scroll_the_list_by_a_screenful_and_leave_the_selection() {
    let dir = sandbox();
    for i in 0..100 {
        fs::write(dir.path().join(format!("more-{i:03}.txt")), "text").unwrap();
    }
    let (mut app, id) = paging_view(dir.path(), PathType::List);
    let a = app.row("file-01.txt");
    app.click(a);
    let page = app.model.list_scroll.viewport_height;
    assert!(page > 100.0, "the list reported its height");

    app.named(Named::PageDown, Code::PageDown, Modifiers::empty());
    assert_eq!(app.offset(&id), page);
    assert_eq!(
        app.model.list_scroll.scroll_y, page,
        "rows follow the scroll"
    );
    app.named(Named::PageDown, Code::PageDown, Modifiers::empty());
    assert_eq!(app.offset(&id), 2.0 * page);
    app.named(Named::PageUp, Code::PageUp, Modifiers::empty());
    assert_eq!(app.offset(&id), page);

    app.named(Named::End, Code::End, Modifiers::empty());
    let bottom = app.offset(&id);
    assert!(bottom > 2.0 * page, "160 rows run past two screens");
    app.named(Named::PageDown, Code::PageDown, Modifiers::empty());
    assert_eq!(app.offset(&id), bottom, "the end is the end");
    app.named(Named::Home, Code::Home, Modifiers::empty());
    assert_eq!(app.offset(&id), 0.0);

    assert_eq!(app.selected(), names(&["file-01.txt"]));
}

#[test]
fn page_keys_scroll_the_icon_grid() {
    let dir = sandbox();
    let (mut app, id) = paging_view(dir.path(), PathType::Icon);
    app.named(Named::End, Code::End, Modifiers::empty());
    assert!(app.offset(&id) > 0.0);
    app.named(Named::Home, Code::Home, Modifiers::empty());
    assert_eq!(app.offset(&id), 0.0);
    app.named(Named::PageDown, Code::PageDown, Modifiers::empty());
    assert!(app.offset(&id) > 0.0);
    assert!(
        app.model.selected_entries.is_empty(),
        "nothing was selected"
    );
}

#[test]
fn page_keys_scroll_the_column_holding_the_selection() {
    let dir = sandbox();
    let (mut app, id) = paging_view(dir.path(), PathType::Column);
    assert_eq!(id, app.model.directory_columns[0].scroll_id);
    app.named(Named::PageDown, Code::PageDown, Modifiers::empty());
    assert!(app.offset(&id) > 0.0);
    app.named(Named::Home, Code::Home, Modifiers::empty());
    assert_eq!(app.offset(&id), 0.0);
}

#[test]
fn page_keys_leave_a_focused_search_field_alone() {
    let dir = sandbox();
    let (mut app, id) = paging_view(dir.path(), PathType::List);
    app.model.search.focused = true;
    app.named(Named::PageDown, Code::PageDown, Modifiers::empty());
    assert_eq!(app.offset(&id), 0.0);
}

#[test]
fn page_keys_with_command_or_alt_are_not_paging() {
    let key = Key::Named(Named::PageDown);
    assert_eq!(
        PageScroll::for_key(&key, Modifiers::empty()),
        Some(PageScroll::Down)
    );
    assert_eq!(
        PageScroll::for_key(&key, Modifiers::SHIFT),
        Some(PageScroll::Down)
    );
    assert_eq!(PageScroll::for_key(&key, Modifiers::CTRL), None);
    assert_eq!(PageScroll::for_key(&key, Modifiers::ALT), None);
    let home = Key::Named(Named::Home);
    assert_eq!(
        PageScroll::for_key(&home, Modifiers::empty()),
        Some(PageScroll::Top)
    );
    let end = Key::Named(Named::End);
    assert_eq!(
        PageScroll::for_key(&end, Modifiers::empty()),
        Some(PageScroll::Bottom)
    );
}

#[test]
fn delete_and_command_backspace_move_the_clicked_file_to_the_trash() {
    let dir = sandbox();
    let mut app = App::open(dir.path(), PathType::List);
    let a = app.row("file-10.txt");
    app.click(a);
    app.named(Named::Delete, Code::Delete, Modifiers::empty());
    assert_eq!(
        exists(dir.path(), "file-10.txt"),
        !cfg!(target_os = "linux"),
        "a bare Delete trashes on Linux only"
    );

    let b = app.row("file-11.txt");
    app.click(b);
    app.named(Named::Backspace, Code::Backspace, Modifiers::COMMAND);
    assert!(!exists(dir.path(), "file-11.txt"));

    let c = app.row("file-12.txt");
    app.click(c);
    app.named(Named::Backspace, Code::Backspace, Modifiers::empty());
    assert!(
        exists(dir.path(), "file-12.txt"),
        "a bare Backspace never trashes"
    );
    app.named(Named::Delete, Code::Delete, Modifiers::SHIFT);
    assert!(exists(dir.path(), "file-12.txt"), "nor Shift+Delete");
}

#[test]
fn delete_is_left_to_a_focused_text_field() {
    let dir = sandbox();
    let mut app = App::open(dir.path(), PathType::List);
    let a = app.row("file-13.txt");
    app.click(a);
    assert!(trashes_on_plain_delete(Modifiers::empty(), &app.model) == cfg!(target_os = "linux"));
    app.model.search.focused = true;
    assert!(!trashes_on_plain_delete(Modifiers::empty(), &app.model));
    app.named(Named::Delete, Code::Delete, Modifiers::empty());
    assert!(exists(dir.path(), "file-13.txt"));
}

#[test]
fn losing_focus_forgets_held_modifiers() {
    let mut model = Fyndyr::default();
    let _ = update(
        &mut model,
        Message::Event {
            event: Event::Keyboard(iced::keyboard::Event::ModifiersChanged(Modifiers::CTRL)),
        },
    );
    assert!(model.active_modifiers.control());
    let _ = update(
        &mut model,
        Message::Event {
            event: Event::Window(iced::window::Event::Unfocused),
        },
    );
    assert!(model.active_modifiers.is_empty());
}

#[test]
fn a_click_after_a_lost_ctrl_release_selects_only_that_item() {
    let dir = sandbox();
    let mut app = App::open(dir.path(), PathType::List);
    let a = app.row("file-02.txt");
    app.click(a);
    // Ctrl went down, then the compositor took the keyboard before it came up
    app.frame(
        &[Event::Keyboard(iced::keyboard::Event::ModifiersChanged(
            Modifiers::CTRL,
        ))],
        mouse::Cursor::Unavailable,
    );
    app.frame(
        &[Event::Window(iced::window::Event::Unfocused)],
        mouse::Cursor::Unavailable,
    );
    app.frame(
        &[Event::Window(iced::window::Event::Focused)],
        mouse::Cursor::Unavailable,
    );
    let b = app.row("file-07.txt");
    app.click(b);
    assert_eq!(app.selected(), names(&["file-07.txt"]));
}

fn modifiers(app: &mut App, modifiers: Modifiers) {
    app.frame(
        &[Event::Keyboard(iced::keyboard::Event::ModifiersChanged(
            modifiers,
        ))],
        mouse::Cursor::Unavailable,
    );
}

fn focus(app: &mut App, focused: bool) {
    let event = if focused {
        iced::window::Event::Focused
    } else {
        iced::window::Event::Unfocused
    };
    app.frame(&[Event::Window(event)], mouse::Cursor::Unavailable);
}

// What winit sends on Wayland (Hyprland) when focus leaves and returns:
// no modifiers, then Unfocused; Focused, then the modifiers still held
#[test]
fn a_ctrl_let_go_of_in_another_window_is_not_held_on_return() {
    let dir = sandbox();
    let mut app = App::open(dir.path(), PathType::List);
    let a = app.row("file-02.txt");
    app.click(a);
    modifiers(&mut app, Modifiers::CTRL);
    modifiers(&mut app, Modifiers::empty());
    focus(&mut app, false);
    focus(&mut app, true);
    modifiers(&mut app, Modifiers::empty());
    let b = app.row("file-07.txt");
    app.click(b);
    assert_eq!(app.selected(), names(&["file-07.txt"]));
}

#[test]
fn a_ctrl_still_down_on_return_is_held_again() {
    let dir = sandbox();
    let mut app = App::open(dir.path(), PathType::List);
    let a = app.row("file-02.txt");
    app.click(a);
    modifiers(&mut app, Modifiers::CTRL);
    modifiers(&mut app, Modifiers::empty());
    focus(&mut app, false);
    focus(&mut app, true);
    modifiers(&mut app, Modifiers::CTRL);
    let b = app.row("file-07.txt");
    app.click(b);
    assert_eq!(app.selected(), names(&["file-02.txt", "file-07.txt"]));
    modifiers(&mut app, Modifiers::empty());
    assert!(app.model.active_modifiers.is_empty());
}

fn with_menu_on(file: &str, dir: &Path) -> App {
    let mut app = App::open(dir, PathType::List);
    let at = app.row(file);
    app.right_click(at);
    assert!(app.model.context_menu_state.is_some());
    app
}

#[test]
fn escape_closes_the_menu_without_acting() {
    let dir = sandbox();
    let mut app = with_menu_on("file-03.txt", dir.path());
    app.named(Named::Escape, Code::Escape, Modifiers::empty());
    assert!(app.model.context_menu_state.is_none());
    assert!(exists(dir.path(), "file-03.txt"));
    assert!(app.model.clipboard.is_none());
    assert_eq!(
        app.selected(),
        names(&["file-03.txt"]),
        "only the menu closed"
    );
}

#[test]
fn a_click_on_another_row_only_closes_the_menu() {
    let dir = sandbox();
    let mut app = App::open(dir.path(), PathType::List);
    let other = app.row("file-09.txt");
    let at = app.row("file-04.txt");
    app.right_click(at);
    app.click(other);
    assert!(app.model.context_menu_state.is_none());
    assert_eq!(app.selected(), names(&["file-04.txt"]));
    assert!(exists(dir.path(), "file-04.txt"));
}

#[test]
fn a_click_on_the_toolbar_only_closes_the_menu_and_the_next_one_works() {
    let dir = sandbox();
    let mut app = App::open(dir.path(), PathType::List);
    let icon = app.view_button(PathType::Icon);
    let at = app.row("file-05.txt");
    app.right_click(at);
    app.click(icon);
    assert!(app.model.context_menu_state.is_none());
    assert_eq!(
        app.model.path_type,
        PathType::List,
        "the click closed the menu"
    );
    assert_eq!(app.selected(), names(&["file-05.txt"]));
    app.click(icon);
    assert_eq!(app.model.path_type, PathType::Icon);
}

#[test]
fn right_clicking_another_row_moves_the_menu_there() {
    let dir = sandbox();
    let mut app = App::open(dir.path(), PathType::List);
    let second = app.row("file-11.txt");
    let first = app.row("file-06.txt");
    app.right_click(first);
    let before = app.model.context_menu_state.as_ref().unwrap().position;
    app.right_click(second);
    let menu = app.model.context_menu_state.as_ref().expect("a menu");
    assert_ne!(menu.position, before);
    assert_eq!(menu.position, second);
    assert_eq!(app.selected(), names(&["file-11.txt"]));
    app.choose("Move to Trash");
    assert!(exists(dir.path(), "file-06.txt"));
    assert!(!exists(dir.path(), "file-11.txt"));
}
