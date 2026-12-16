use futures::StreamExt;
use fyndyr::app::message::{InfoMessage, Message};
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::app::view::view;
use fyndyr::message_handlers::paging::paging_target;
use fyndyr::services::drag_and_drop::payload::DragPayload;
use fyndyr::services::drag_and_drop::state::DragState;
use fyndyr::services::shutdown::ShutdownPhase;
use fyndyr::ui::confirm_dialog::state::{ConfirmAction, ConfirmDialog};
use fyndyr::ui::context_menu::item::ContextMenuItem;
use fyndyr::ui::info::overlay::InfoOverlay;
use fyndyr::ui::jobs::state::JobKind;
use fyndyr::ui::path::path_type::PathType;
use fyndyr::ui::toast::state::ToastKind;
use iced::advanced::renderer::{Headless, Settings as RendererSettings, Style};
use iced::advanced::shell::{Bus, Waker};
use iced::advanced::widget::operation::{Outcome, Scrollable};
use iced::advanced::widget::{Id, Operation};
use iced::widget::operation::scrollable::AbsoluteOffset;
use iced::widget::operation::{self, Animation};
use iced::{event, mouse, Color, Event, Point, Rectangle, Size, Task, Vector};
use iced_runtime::user_interface::{Cache, UserInterface};
use std::fs;
use std::path::Path;
use std::sync::Once;

const WINDOW: Size = Size::new(1440.0, 900.0);

static DATA_HOME: Once = Once::new();

/// Returns a folder of 300 files.
fn folder() -> tempfile::TempDir {
    let tmp = env!("CARGO_TARGET_TMPDIR");
    DATA_HOME.call_once(|| {
        let data = Path::new(tmp).join("context-menu-scroll-data");
        fs::create_dir_all(&data).unwrap();
        std::env::set_var("XDG_DATA_HOME", data);
    });
    let dir = tempfile::tempdir_in(tmp).unwrap();
    for i in 0..300 {
        fs::write(dir.path().join(format!("file-{i:03}.txt")), "text").unwrap();
    }
    dir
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

    /// Scrolls the view down by `y`, as a wheel would.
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
        let cache = std::mem::take(&mut self.cache);
        let mut ui = UserInterface::build(view(&self.model), WINDOW, cache, &mut self.renderer);
        let mut offset = Offset(id, None);
        ui.operate(&self.renderer, &mut offset);
        self.cache = ui.into_cache();
        offset.1.expect("scrollable shown")
    }

    /// Returns how far the scrolled view is scrolled.
    fn scrolled(&mut self) -> f32 {
        let (id, _) = paging_target(&self.model).expect("a view to scroll");
        self.offset(&id)
    }

    /// Right-clicks the item at `at`, opening its context menu.
    fn right_click_an_item(&mut self, at: Point) {
        self.model.selected_entries.clear();
        self.mouse(at, mouse::Button::Right);
        assert!(
            self.model.context_menu_state.is_some() && !self.model.selected_entries.is_empty(),
            "an item is at {at:?}"
        );
    }
}

/// Returns a point on an item in each view.
fn item_in(path_type: PathType) -> Point {
    match path_type {
        PathType::List => Point::new(300.0, 140.0),
        _ => Point::new(300.0, 100.0),
    }
}

fn scrolled_app(path_type: PathType) -> (tempfile::TempDir, App, f32) {
    let dir = folder();
    let mut app = App::open(dir.path(), path_type);
    let scrolled = app.scroll(1500.0);
    assert!(scrolled > 500.0, "the view is scrolled down ({scrolled})");
    (dir, app, scrolled)
}

fn right_click_keeps_scroll(path_type: PathType) {
    let (_dir, mut app, scrolled) = scrolled_app(path_type);
    app.right_click_an_item(item_in(path_type));
    assert!(app.model.context_menu_state.is_some());
    assert_eq!(app.scrolled(), scrolled, "the menu opened over the view");

    app.frame(&[], mouse::Cursor::Available(Point::new(500.0, 300.0)));
    assert_eq!(app.scrolled(), scrolled, "the menu stays open");
}

#[test]
fn right_click_in_the_list_keeps_the_scroll() {
    right_click_keeps_scroll(PathType::List);
}

#[test]
fn right_click_in_the_icons_keeps_the_scroll() {
    right_click_keeps_scroll(PathType::Icon);
}

#[test]
fn right_click_in_a_column_keeps_the_scroll() {
    right_click_keeps_scroll(PathType::Column);
}

fn closing_the_menu_keeps_scroll(path_type: PathType) {
    let (_dir, mut app, scrolled) = scrolled_app(path_type);
    app.right_click_an_item(item_in(path_type));
    app.send(Message::CloseContextMenu);
    app.frame(&[], mouse::Cursor::Unavailable);
    assert!(app.model.context_menu_state.is_none());
    assert_eq!(app.scrolled(), scrolled, "the menu was closed");

    app.right_click_an_item(item_in(path_type));
    let menu = app.model.context_menu_state.as_ref().unwrap();
    let action = menu
        .items
        .iter()
        .find_map(|item| match item {
            ContextMenuItem::Action {
                label,
                action,
                enabled: true,
                ..
            } if label.starts_with("Copy") => Some(action.clone()),
            _ => None,
        })
        .expect("Copy in the menu");
    app.send(Message::ContextMenuAction { action });
    app.frame(&[], mouse::Cursor::Unavailable);
    assert!(app.model.context_menu_state.is_none());
    assert_eq!(app.scrolled(), scrolled, "an item was chosen");
}

#[test]
fn closing_the_menu_in_the_list_keeps_the_scroll() {
    closing_the_menu_keeps_scroll(PathType::List);
}

#[test]
fn closing_the_menu_in_the_icons_keeps_the_scroll() {
    closing_the_menu_keeps_scroll(PathType::Icon);
}

#[test]
fn closing_the_menu_in_a_column_keeps_the_scroll() {
    closing_the_menu_keeps_scroll(PathType::Column);
}

/// Shows an overlay over the folder, then removes it.
struct Overlay {
    name: &'static str,
    show: fn(&mut App),
    hide: fn(&mut App),
}

fn overlays() -> Vec<Overlay> {
    vec![
        Overlay {
            name: "a toast",
            show: |app| {
                app.model.toasts.push(ToastKind::Info, "Copied", "1 item");
            },
            hide: |app| {
                let id = app.model.toasts.items()[0].id;
                app.send(Message::DismissToast { id });
            },
        },
        Overlay {
            name: "a job notice",
            show: |app| {
                app.model.jobs.start(JobKind::Paste, "Copying".into());
            },
            hide: |app| {
                let id = app.model.jobs.items()[0].id;
                app.model.jobs.finish(id);
            },
        },
        Overlay {
            name: "Get Info",
            show: |app| {
                let entry = app.model.file_system_entries[0].clone();
                app.send(Message::Info(InfoMessage::Open {
                    overlay: InfoOverlay::Path(fyndyr::ui::path::info::PathInfo {
                        entry,
                        stats: Default::default(),
                        trash_details: None,
                    }),
                }));
            },
            hide: |app| app.send(Message::Info(InfoMessage::Close)),
        },
        Overlay {
            name: "the About window",
            show: |app| app.model.about_open = true,
            hide: |app| app.model.about_open = false,
        },
        Overlay {
            name: "a confirmation",
            show: |app| {
                app.model.confirm_dialog = Some(ConfirmDialog {
                    title: "Empty Trash?".into(),
                    message: "This can't be undone".into(),
                    confirm_label: "Empty".into(),
                    destructive: true,
                    action: ConfirmAction::EmptyTrash,
                });
            },
            hide: |app| app.model.confirm_dialog = None,
        },
        Overlay {
            name: "a drag",
            show: |app| {
                let entries = app.model.file_system_entries[..2].to_vec();
                let items = fyndyr::file_systems::tagged_entries::TaggedEntries::new(
                    app.model.file_system.clone(),
                    entries,
                );
                app.model.drag_state = Some(DragState::Active {
                    payload: DragPayload::Entries { items },
                    cursor_position: Point::new(500.0, 300.0),
                });
            },
            hide: |app| app.model.drag_state = None,
        },
        Overlay {
            name: "the quit prompt",
            show: |app| app.model.shutdown.phase = ShutdownPhase::Confirming,
            hide: |app| app.model.shutdown.phase = ShutdownPhase::Running,
        },
    ]
}

fn other_windows_keep_scroll(path_type: PathType) {
    let (_dir, mut app, scrolled) = scrolled_app(path_type);
    for overlay in overlays() {
        (overlay.show)(&mut app);
        app.frame(&[], mouse::Cursor::Unavailable);
        assert_eq!(app.scrolled(), scrolled, "{} is up", overlay.name);
        (overlay.hide)(&mut app);
        app.frame(&[], mouse::Cursor::Unavailable);
        assert_eq!(app.scrolled(), scrolled, "{} is gone", overlay.name);
    }
}

#[test]
fn other_windows_over_the_list_keep_the_scroll() {
    other_windows_keep_scroll(PathType::List);
}

#[test]
fn other_windows_over_the_icons_keep_the_scroll() {
    other_windows_keep_scroll(PathType::Icon);
}

#[test]
fn other_windows_over_a_column_keep_the_scroll() {
    other_windows_keep_scroll(PathType::Column);
}

/// Opening a menu on an item in one of two scrolled columns leaves both where they were.
#[test]
fn right_click_keeps_every_column_scrolled() {
    let dir = folder();
    let sub = dir.path().join("sub");
    fs::create_dir(&sub).unwrap();
    for i in 0..300 {
        fs::write(sub.join(format!("inner-{i:03}.txt")), "text").unwrap();
    }
    let mut app = App::open(dir.path(), PathType::Column);
    let entry = app.model.directory_columns[0]
        .entries
        .iter()
        .find(|entry| entry.path == sub)
        .expect("the sub folder is listed")
        .clone();
    app.send(Message::ColumnEntryPressed { index: 0, entry });
    app.frame(&[], mouse::Cursor::Unavailable);
    assert_eq!(
        app.model.directory_columns.len(),
        2,
        "sub is open beside it"
    );

    let ids: Vec<Id> = app
        .model
        .directory_columns
        .iter()
        .map(|column| column.scroll_id.clone())
        .collect();
    let before: Vec<f32> = ids
        .iter()
        .enumerate()
        .map(|(index, id)| {
            let task = operation::scrollable::scroll_by(
                id.clone(),
                AbsoluteOffset {
                    x: 0.0,
                    y: 600.0 + 300.0 * index as f32,
                },
                Animation::Instant,
            );
            let mut messages = Vec::new();
            run(task, &mut messages, &mut app.operations);
            app.frame(&[], mouse::Cursor::Unavailable);
            app.offset(id)
        })
        .collect();
    assert!(before.iter().all(|offset| *offset > 300.0), "{before:?}");
    assert_ne!(before[0], before[1]);

    app.right_click_an_item(item_in(PathType::Column));
    let after: Vec<f32> = ids.iter().map(|id| app.offset(id)).collect();
    assert_eq!(after, before, "both columns stay where they were");
}
