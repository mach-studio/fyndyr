//! Every plain-text file, whatever its name, shows a text page in icon view, as `.txt` files did.
//! Column view's preview and Get Info show the text of text files.
//! Uses the real views, laid out headlessly in software.
use futures::StreamExt;
use fyndyr::app::message::{InfoMessage, Message};
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::app::view::view;
use fyndyr::message_handlers::cache::may_be_text;
use fyndyr::message_handlers::info::selection_info;
use fyndyr::ui::path::path_type::PathType;
use iced::advanced::renderer::{Headless, Settings as RendererSettings, Style};
use iced::advanced::shell::{Bus, Waker};
use iced::advanced::widget::operation::{Outcome, Text};
use iced::advanced::widget::Operation;
use iced::{event, mouse, Color, Event, Point, Rectangle, Size, Task};
use iced_runtime::user_interface::{Cache, UserInterface};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Once;

const WINDOW: Size = Size::new(1440.0, 900.0);

static DATA_HOME: Once = Once::new();

fn sandbox() -> tempfile::TempDir {
    let tmp = env!("CARGO_TARGET_TMPDIR");
    DATA_HOME.call_once(|| {
        let data = Path::new(tmp).join("text-page-preview-data");
        fs::create_dir_all(&data).unwrap();
        std::env::set_var("XDG_DATA_HOME", data);
    });
    tempfile::tempdir_in(tmp).unwrap()
}

const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x08, 0x08, 0x02, 0x00, 0x00, 0x00, 0x4b, 0x6d, 0x29,
    0xdc, 0x00, 0x00, 0x00, 0x12, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0x80,
    0x15, 0x61, 0x17, 0x1d, 0xb4, 0x12, 0x00, 0x28, 0xff, 0x3f, 0xc1, 0x6e, 0xec, 0xdf, 0x61, 0x00,
    0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

/// Returns the test folder's files, and a marker line each text file starts with.
const TEXT_FILES: [(&str, &str); 6] = [
    ("main.rs", "fn mainmarker() {}"),
    ("Cargo.toml", "[tomlmarker]"),
    ("notes.md", "# mdmarker"),
    ("README", "readmemarker"),
    (".bashrc", "dotfilemarker"),
    ("utf8.txt", "caf\u{e9} utf8marker \u{65e5}\u{672c}\u{8a9e}"),
];

fn folder() -> tempfile::TempDir {
    folder_with_image(true)
}

fn folder_with_image(image: bool) -> tempfile::TempDir {
    let dir = sandbox();
    for (name, marker) in TEXT_FILES {
        fs::write(dir.path().join(name), format!("{marker}\nsecond line\n")).unwrap();
    }
    fs::write(
        dir.path().join("blob.bin"),
        b"PK\x03\x04\0\0\0\0binarymarker",
    )
    .unwrap();
    // Latin-1 "caf\xe9", which isn't UTF-8
    fs::write(dir.path().join("latin1.dat"), b"caf\xe9 latinmarker\n").unwrap();
    if image {
        fs::write(dir.path().join("photo.png"), PNG).unwrap();
    }
    fs::write(
        dir.path().join("logo.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>\n",
    )
    .unwrap();
    dir
}

struct App {
    model: Fyndyr,
    renderer: iced::Renderer,
    cache: Cache,
    dir: PathBuf,
}

fn run(task: Task<Message>, messages: &mut Vec<Message>) {
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return;
    };
    futures::executor::block_on(async {
        while let Some(action) = stream.next().await {
            if let iced_runtime::Action::Output(message) = action {
                messages.push(message);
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
        let mut model = Fyndyr {
            window_size: WINDOW,
            path_type,
            ..Fyndyr::default()
        };

        model.settings.show_hidden_files = true;
        let mut app = App {
            model,
            renderer,
            cache: Cache::new(),
            dir: dir.to_path_buf(),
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
            run(task, &mut next);
            queue.extend(next.into_iter().rev());
        }
    }

    fn frame(&mut self, events: &[Event], cursor: mouse::Cursor) {
        let cache = std::mem::take(&mut self.cache);
        let mut ui = UserInterface::build(view(&self.model), WINDOW, cache, &mut self.renderer);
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
    }

    /// Returns every text the view draws, with its position.
    fn texts(&mut self) -> Vec<(Rectangle, String)> {
        struct Texts(Vec<(Rectangle, String)>);
        impl Operation for Texts {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }
            fn text(
                &mut self,
                _id: Option<&iced::advanced::widget::Id>,
                bounds: Rectangle,
                text: &mut dyn Text,
            ) {
                self.0.push((bounds, text.text().into_owned()));
            }
            fn finish(&self) -> Outcome<()> {
                Outcome::None
            }
        }
        let cache = std::mem::take(&mut self.cache);
        let mut ui = UserInterface::build(view(&self.model), WINDOW, cache, &mut self.renderer);
        let mut texts = Texts(Vec::new());
        ui.operate(&self.renderer, &mut texts);
        self.cache = ui.into_cache();
        texts.0
    }

    fn draws(&mut self, needle: &str) -> bool {
        self.texts().iter().any(|(_, t)| t.contains(needle))
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// Selects `name` by clicking its row or tile, found from its label.
    fn select(&mut self, name: &str) {
        let label = self
            .texts()
            .into_iter()
            .find(|(_, t)| t == name)
            .unwrap_or_else(|| panic!("{name} is shown"))
            .0;

        let at = Point::new(label.center_x(), label.center_y());
        let cursor = mouse::Cursor::Available(at);
        self.frame(
            &[Event::Mouse(mouse::Event::CursorMoved { position: at })],
            cursor,
        );
        self.frame(
            &[Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Left,
            ))],
            cursor,
        );
        self.frame(
            &[Event::Mouse(mouse::Event::ButtonReleased(
                mouse::Button::Left,
            ))],
            cursor,
        );
        self.frame(&[], cursor);
    }
}

#[test]
fn icon_view_shows_every_text_file_on_a_page() {
    let dir = folder();
    let mut app = App::open(dir.path(), PathType::Icon);
    for (name, marker) in TEXT_FILES {
        let path = app.path(name);
        assert!(app.model.text_pages.contains(&path), "{name} is a page");
        assert!(
            app.draws(marker.split(' ').next().unwrap()),
            "{name}'s page shows its first line"
        );
    }
}

#[test]
fn icon_view_badges_a_page_with_its_extension() {
    let dir = folder();
    let mut app = App::open(dir.path(), PathType::Icon);
    let texts: Vec<String> = app.texts().into_iter().map(|(_, t)| t).collect();
    for badge in ["RS", "TOML", "MD", "TXT"] {
        assert!(texts.iter().any(|t| t == badge), "{badge} badge: {texts:?}");
    }
}

#[test]
fn icon_view_keeps_the_icons_of_files_that_are_not_text() {
    let dir = folder();
    let mut app = App::open(dir.path(), PathType::Icon);
    for name in ["blob.bin", "latin1.dat", "photo.png", "logo.svg"] {
        let path = app.path(name);
        assert!(!app.model.text_pages.contains(&path), "{name} is no page");
        assert!(
            app.model.text_previews_read.contains(&path)
                || name == "photo.png"
                || name == "logo.svg",
            "{name} was read to see"
        );
    }
    assert!(!app.draws("binarymarker"));
    assert!(!app.draws("latinmarker"));

    assert!(app.model.image_cache.contains_key(&app.path("photo.png")));
}

#[test]
fn pictures_and_other_kinds_that_are_never_text_are_not_read() {
    let dir = folder();
    let app = App::open(dir.path(), PathType::Icon);
    for name in ["photo.png", "logo.svg"] {
        let entry = app
            .model
            .file_system_entries
            .iter()
            .find(|e| e.path == app.path(name))
            .unwrap();
        assert!(!may_be_text(entry), "{name}");
        assert!(!app.model.text_previews_read.contains(&app.path(name)));
    }
    for (name, _) in TEXT_FILES {
        let entry = app
            .model
            .file_system_entries
            .iter()
            .find(|e| e.path == app.path(name))
            .unwrap();
        assert!(may_be_text(entry), "{name}");
    }
}

#[test]
fn column_view_previews_every_text_file() {
    let dir = folder();
    for (name, marker) in TEXT_FILES {
        let mut app = App::open(dir.path(), PathType::Column);
        app.select(name);
        assert!(
            app.model
                .selected_entries
                .iter()
                .any(|e| e.path == app.path(name)),
            "{name} is selected"
        );
        assert!(
            app.draws(marker.split(' ').next().unwrap()),
            "column view previews {name}"
        );
    }
}

#[test]
fn column_view_keeps_the_icons_of_files_that_are_not_text() {
    let dir = folder();
    for (name, marker) in [("blob.bin", "binarymarker"), ("latin1.dat", "latinmarker")] {
        let mut app = App::open(dir.path(), PathType::Column);
        app.select(name);
        assert!(!app.draws(marker), "column view shows {name}'s icon");
    }
    let mut app = App::open(dir.path(), PathType::Column);
    app.select("photo.png");
    assert!(app.model.image_cache.contains_key(&app.path("photo.png")));
}

#[test]
fn list_view_is_unchanged() {
    let dir = folder();
    let mut app = App::open(dir.path(), PathType::List);
    for (_, marker) in TEXT_FILES {
        assert!(!app.draws(marker.split(' ').next().unwrap()));
    }
    let texts: Vec<String> = app.texts().into_iter().map(|(_, t)| t).collect();
    assert!(!texts.iter().any(|t| t == "RS" || t == "TOML"));
}

fn get_info(app: &mut App) {
    let overlay = selection_info(&app.model).expect("Get Info is offered");
    app.send(Message::Info(InfoMessage::Open { overlay }));
    app.frame(&[], mouse::Cursor::Unavailable);
}

#[test]
fn get_info_shows_the_text_of_text_files_and_icons_otherwise() {
    let dir = folder();
    for (name, marker) in TEXT_FILES {
        let mut app = App::open(dir.path(), PathType::Icon);
        app.select(name);
        get_info(&mut app);
        assert!(
            app.draws(marker.split(' ').next().unwrap()),
            "Get Info shows the text of {name}"
        );
    }
    for (name, marker) in [("blob.bin", "binarymarker"), ("latin1.dat", "latinmarker")] {
        let mut app = App::open(dir.path(), PathType::Icon);
        app.select(name);
        get_info(&mut app);
        assert!(!app.draws(marker), "Get Info shows {name}'s icon");
    }
}
