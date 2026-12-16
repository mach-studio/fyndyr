//! Right-clicking empty space below the items in list, icon and column view opens the folder's background menu.
//! In column view, a column's empty space works in that column's folder. Right-clicking a row still opens the item menu.
//! Uses the real view in software, driven by mouse events.
use futures::StreamExt;
use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::app::view::view;
use fyndyr::file_systems::tagged_entries::TaggedEntries;
use fyndyr::message_handlers::paging::paging_target;
use fyndyr::ui::context_menu::item::ContextMenuItem;
use fyndyr::ui::path::path_type::PathType;
use iced::advanced::renderer::{Headless, Settings as RendererSettings, Style};
use iced::advanced::shell::{Bus, Waker};
use iced::advanced::widget::operation::Scrollable;
use iced::advanced::widget::Id;
use iced::advanced::widget::Operation;
use iced::widget::operation::scrollable::AbsoluteOffset;
use iced::widget::operation::{self, Animation};
use iced::{event, mouse, Color, Event, Point, Size, Task};
use iced::{Rectangle, Vector};
use iced_runtime::user_interface::{Cache, UserInterface};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Once;

const WINDOW: Size = Size::new(1440.0, 900.0);

static DATA_HOME: Once = Once::new();

fn sandbox() -> tempfile::TempDir {
    let tmp = env!("CARGO_TARGET_TMPDIR");
    DATA_HOME.call_once(|| {
        let data = Path::new(tmp).join("background-context-menu-data");
        fs::create_dir_all(&data).unwrap();
        std::env::set_var("XDG_DATA_HOME", data);
    });
    tempfile::tempdir_in(tmp).unwrap()
}

/// Returns `root` with `count` files.
fn folder_with(root: &Path, count: usize) {
    fs::create_dir_all(root).unwrap();
    for i in 0..count {
        fs::write(root.join(format!("file-{i:02}.txt")), "text").unwrap();
    }
}

struct App {
    model: Fyndyr,
    renderer: iced::Renderer,
    cache: Cache,
    operations: Vec<Box<dyn Operation>>,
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

    fn send(&mut self, message: Message) {
        let mut queue = vec![message];
        while let Some(message) = queue.pop() {
            let task = update(&mut self.model, message);
            let mut next = Vec::new();
            run(task, &mut next, &mut self.operations);
            queue.extend(next.into_iter().rev());
        }
    }

    fn frame(&mut self, events: &[Event], cursor: mouse::Cursor) {
        let cache = std::mem::take(&mut self.cache);
        let mut ui = UserInterface::build(view(&self.model), WINDOW, cache, &mut self.renderer);
        for mut operation in std::mem::take(&mut self.operations) {
            loop {
                ui.operate(&self.renderer, operation.as_mut());
                match operation.finish() {
                    iced::advanced::widget::operation::Outcome::Chain(next) => operation = next,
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
        let style = Style {
            text_color: Color::WHITE,
        };
        ui.draw(
            &mut self.renderer,
            &self.model.settings.theme(),
            &style,
            cursor,
        );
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

    fn right_click(&mut self, at: Point) {
        self.send(Message::CloseContextMenu);
        self.mouse(at, mouse::Button::Right);
    }

    fn left_click(&mut self, at: Point) {
        self.mouse(at, mouse::Button::Left);
    }

    /// Returns the open menu's item labels, without separators.
    fn menu_labels(&self) -> Vec<String> {
        let menu = self.model.context_menu_state.as_ref().expect("menu open");
        menu.items
            .iter()
            .filter_map(|item| match item {
                ContextMenuItem::Action { label, .. } | ContextMenuItem::SubMenu { label, .. } => {
                    Some(label.clone())
                }
                _ => None,
            })
            .collect()
    }

    /// Chooses the open menu item whose label starts with `label`.
    fn choose(&mut self, label: &str) {
        let menu = self.model.context_menu_state.as_ref().expect("menu open");
        let action = menu
            .items
            .iter()
            .find_map(|item| match item {
                ContextMenuItem::Action {
                    label: l,
                    action,
                    enabled: true,
                    ..
                } if l.starts_with(label) => Some((**action).clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{label} in the menu"));
        self.send(Message::ContextMenuAction {
            action: Box::new(action),
        });
    }
}

fn background_labels() -> Vec<String> {
    ["New Folder", "New File", "Paste", "Get Info", "Sort By"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// Returns empty space below the rows, near the bottom of the content area.
const EMPTY: Point = Point::new(700.0, 780.0);

fn assert_background_menu(app: &App) {
    assert!(app.model.context_menu_state.is_some(), "a menu is open");
    assert_eq!(app.menu_labels(), background_labels());
}

#[test]
fn list_view_empty_space_opens_the_background_menu() {
    let dir = sandbox();
    folder_with(dir.path(), 3);
    let mut app = App::open(dir.path(), PathType::List);
    app.right_click(EMPTY);
    assert_background_menu(&app);
}

#[test]
fn list_view_empty_folder_opens_the_background_menu() {
    let dir = sandbox();
    let mut app = App::open(dir.path(), PathType::List);
    app.right_click(EMPTY);
    assert_background_menu(&app);
    app.right_click(Point::new(400.0, 300.0));
    assert_background_menu(&app);
}

#[test]
fn list_view_row_right_click_still_opens_the_item_menu() {
    let dir = sandbox();
    folder_with(dir.path(), 3);
    let mut app = App::open(dir.path(), PathType::List);
    app.right_click(Point::new(300.0, 140.0));
    assert!(app.model.context_menu_state.is_some());
    let labels = app.menu_labels();
    assert!(labels.iter().any(|l| l == "Open"), "{labels:?}");
    assert!(!labels.iter().any(|l| l == "New Folder"), "{labels:?}");
    assert_eq!(app.model.selected_entries.len(), 1);
}

#[test]
fn list_view_left_click_on_empty_space_opens_no_menu() {
    let dir = sandbox();
    folder_with(dir.path(), 3);
    let mut app = App::open(dir.path(), PathType::List);
    app.left_click(EMPTY);
    assert!(app.model.context_menu_state.is_none());
}

#[test]
fn icon_view_empty_space_opens_the_background_menu() {
    let dir = sandbox();
    folder_with(dir.path(), 3);
    let mut app = App::open(dir.path(), PathType::Icon);
    app.right_click(EMPTY);
    assert_background_menu(&app);
    app.right_click(Point::new(1200.0, 400.0));
    assert_background_menu(&app);
}

#[test]
fn icon_view_empty_folder_opens_the_background_menu() {
    let dir = sandbox();
    let mut app = App::open(dir.path(), PathType::Icon);
    app.right_click(EMPTY);
    assert_background_menu(&app);
}

/// Returns `root/parent/child`, each with a few files.
fn nested() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = sandbox();
    let parent = dir.path().join("parent");
    let child = parent.join("child");
    folder_with(dir.path(), 2);
    folder_with(&parent, 2);
    folder_with(&child, 2);
    (dir, parent, child)
}

fn open_column(app: &mut App, index: usize, path: &Path) {
    let entry = app.model.directory_columns[index]
        .entries
        .iter()
        .find(|entry| entry.path == path)
        .unwrap_or_else(|| panic!("{} is listed", path.display()))
        .clone();
    app.send(Message::ColumnEntryPressed { index, entry });
    app.frame(&[], mouse::Cursor::Unavailable);
}

fn column_paths(app: &App) -> Vec<PathBuf> {
    app.model
        .directory_columns
        .iter()
        .map(|column| column.path.clone())
        .collect()
}

/// Opens three columns: root, parent, child. The first is at x ≈ 230..480, after the sidebar.
fn three_columns() -> (tempfile::TempDir, App, PathBuf, PathBuf) {
    let (dir, parent, child) = nested();
    let mut app = App::open(dir.path(), PathType::Column);
    open_column(&mut app, 0, &parent);
    open_column(&mut app, 1, &child);
    assert_eq!(app.model.directory_columns.len(), 3);
    (dir, app, parent, child)
}

#[test]
fn column_view_empty_space_of_the_last_column_opens_the_background_menu() {
    let (_dir, mut app, _parent, child) = three_columns();

    app.right_click(Point::new(830.0, 780.0));
    assert_background_menu(&app);
    assert_eq!(app.model.operation_folder(), child.as_path());
}

#[test]
fn column_view_empty_space_of_an_earlier_column_targets_that_column() {
    let (dir, mut app, _parent, _child) = three_columns();
    let before = column_paths(&app);
    app.right_click(Point::new(330.0, 780.0));
    assert_background_menu(&app);
    assert_eq!(app.model.operation_folder(), dir.path());
    assert_eq!(column_paths(&app), before, "the columns stay as they are");
}

#[test]
fn column_view_row_right_click_still_opens_the_item_menu() {
    let (_dir, mut app, _parent, _child) = three_columns();
    app.right_click(Point::new(330.0, 90.0));
    assert!(app.model.context_menu_state.is_some());
    let labels = app.menu_labels();
    assert!(labels.iter().any(|l| l == "Open"), "{labels:?}");
    assert!(!labels.iter().any(|l| l == "New Folder"), "{labels:?}");
}

fn clipboard_file(app: &mut App, path: &Path) {
    let entry = fyndyr::file_systems::entry::FileSystemEntry::from_local(
        path.to_path_buf(),
        fs::symlink_metadata(path).unwrap(),
    );
    app.model.clipboard = Some(TaggedEntries::new(app.model.file_system.clone(), [entry]));
}

/// Waits for background jobs started by an action.
fn settle(app: &mut App) {
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(20));
        app.frame(&[], mouse::Cursor::Unavailable);
    }
}

#[test]
fn column_view_new_folder_from_an_earlier_column_is_made_there() {
    let (dir, mut app, parent, _child) = three_columns();
    app.right_click(Point::new(330.0, 780.0));
    assert_background_menu(&app);
    app.choose("New Folder");
    settle(&mut app);
    assert!(
        dir.path().join("Untitled folder").is_dir(),
        "made in the first column's folder"
    );
    assert!(!parent.join("Untitled folder").exists());
    assert!(
        app.model.context_menu_folder.is_none(),
        "the target is forgotten"
    );
}

#[test]
fn column_view_new_file_from_an_earlier_column_is_made_there() {
    let (dir, mut app, _parent, _child) = three_columns();
    app.right_click(Point::new(330.0, 780.0));
    app.choose("New File");
    settle(&mut app);
    assert!(dir.path().join("Untitled file").is_file());
}

#[test]
fn column_view_paste_from_an_earlier_column_pastes_there() {
    let (dir, mut app, parent, child) = three_columns();
    let source = sandbox();
    let copied = source.path().join("copied.txt");
    fs::write(&copied, "x").unwrap();
    clipboard_file(&mut app, &copied);
    app.right_click(Point::new(330.0, 780.0));
    assert_background_menu(&app);
    app.choose("Paste");
    settle(&mut app);
    assert!(
        dir.path().join("copied.txt").is_file(),
        "pasted in the first column"
    );
    assert!(!parent.join("copied.txt").exists());
    assert!(!child.join("copied.txt").exists());
}

#[test]
fn column_view_empty_column_opens_the_background_menu() {
    let dir = sandbox();
    let empty = dir.path().join("empty");
    folder_with(dir.path(), 1);
    fs::create_dir(&empty).unwrap();
    let mut app = App::open(dir.path(), PathType::Column);
    open_column(&mut app, 0, &empty);
    assert_eq!(app.model.directory_columns.len(), 2);
    app.right_click(Point::new(560.0, 400.0));
    assert_background_menu(&app);
    assert_eq!(app.model.operation_folder(), empty.as_path());
}

impl App {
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
        let cache = std::mem::take(&mut self.cache);
        let mut ui = UserInterface::build(view(&self.model), WINDOW, cache, &mut self.renderer);
        let mut offset = Offset(id, None);
        ui.operate(&self.renderer, &mut offset);
        self.cache = ui.into_cache();
        offset.1.expect("scrollable shown")
    }

    /// Scrolls the view down by `y` and returns how far it is scrolled.
    fn scroll(&mut self, y: f32) -> f32 {
        let (id, _) = paging_target(&self.model).expect("a view to scroll");
        let task = operation::scrollable::scroll_by(
            id.clone(),
            AbsoluteOffset { x: 0.0, y },
            Animation::Instant,
        );
        let mut messages = Vec::new();
        run(task, &mut messages, &mut self.operations);
        self.frame(&[], mouse::Cursor::Unavailable);
        self.offset(&id)
    }
}

/// Opening and closing the background menu leaves a scrolled view where it was.
fn background_menu_keeps_scroll(path_type: PathType) {
    let dir = sandbox();
    folder_with(dir.path(), 300);
    let mut app = App::open(dir.path(), path_type);
    let scrolled = app.scroll(1500.0);
    assert!(scrolled > 500.0, "{scrolled}");
    // Empty space right of list rows, below icons, and in the first column
    let at = match path_type {
        PathType::Column => Point::new(330.0, 800.0),
        _ => Point::new(1300.0, 800.0),
    };
    app.right_click(at);
    let (id, _) = paging_target(&app.model).unwrap();
    assert!(app.model.context_menu_state.is_some(), "the menu opened");
    assert_eq!(app.offset(&id), scrolled, "the menu opened");
    app.send(Message::CloseContextMenu);
    app.frame(&[], mouse::Cursor::Unavailable);
    assert_eq!(app.offset(&id), scrolled, "the menu closed");
}

#[test]
fn the_background_menu_keeps_the_scroll_in_the_list() {
    background_menu_keeps_scroll(PathType::List);
}

#[test]
fn the_background_menu_keeps_the_scroll_in_the_icons() {
    background_menu_keeps_scroll(PathType::Icon);
}

#[test]
fn the_background_menu_keeps_the_scroll_in_a_column() {
    background_menu_keeps_scroll(PathType::Column);
}
