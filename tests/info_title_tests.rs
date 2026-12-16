//! The Get Info panel's title is the item it's about, not the folder shown.
//! The title is read from the real view, laid out headlessly.
mod common;
use fyndyr::app::message::{InfoMessage, Message};
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::app::view::view;
use fyndyr::file_systems::entry::FileSystemEntry;
use fyndyr::message_handlers::info::selection_info;
use fyndyr::services::persistence::database::schema::Schema;
use fyndyr::ui::favorite::sidebar_item::FavoriteSidebarItem;
use fyndyr::ui::info::overlay::InfoOverlay;
use fyndyr::ui::sidebar::selection::SidebarSelection;
use iced::advanced::renderer::{Headless, Settings as RendererSettings};
use iced::advanced::widget::operation::{Outcome, Text};
use iced::advanced::widget::Operation;
use iced::{Rectangle, Size};
use iced_runtime::user_interface::{Cache, UserInterface};
use std::fs;
use std::path::Path;
use std::sync::Once;

const WINDOW: Size = Size::new(1440.0, 900.0);

fn isolate_home() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::env::set_var("XDG_DATA_HOME", env!("CARGO_TARGET_TMPDIR"));
    });
}

/// Returns a folder `docs` holding `readme.txt`, `notes.txt` and `todo.txt`.
fn folder() -> (tempfile::TempDir, std::path::PathBuf) {
    isolate_home();
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let docs = dir.path().join("docs");
    fs::create_dir(&docs).unwrap();
    for name in ["readme.txt", "notes.txt", "todo.txt"] {
        fs::write(docs.join(name), "text").unwrap();
    }
    (dir, docs)
}

fn entry(path: &Path) -> FileSystemEntry {
    FileSystemEntry::from_local(path.to_path_buf(), fs::symlink_metadata(path).unwrap())
}

/// Returns a window showing `docs`, with its sidebar on that folder.
fn model_in(docs: &Path) -> Fyndyr {
    let mut model = Fyndyr {
        schema: Schema::in_memory().unwrap(),
        window_size: WINDOW,
        active_entry: entry(docs),
        favorites: vec![FavoriteSidebarItem {
            label: "docs".into(),
            icon_unicode: '📁',
            entry: entry(docs),
        }],
        selected_sidebar: SidebarSelection::Favorite(0),
        ..Fyndyr::default()
    };
    model.file_system_entries = ["readme.txt", "notes.txt", "todo.txt"]
        .iter()
        .map(|name| entry(&docs.join(name)))
        .collect();
    model
}

fn select(model: &mut Fyndyr, names: &[&str]) {
    model.selected_entries.clear();
    for name in names {
        let found = model
            .file_system_entries
            .iter()
            .find(|e| e.name() == *name)
            .unwrap()
            .clone();
        model.selected_entries.insert(found.clone());
        model.anchor_entry = Some(found);
    }
}

fn get_info(model: &mut Fyndyr) {
    let overlay = selection_info(model).expect("Get Info is offered");
    let task = update(model, Message::Info(InfoMessage::Open { overlay }));
    common::finish_task(model, task);
}

/// Returns every text drawn inside the Get Info panel, top to bottom.
fn panel_texts(model: &Fyndyr) -> Vec<(f32, String)> {
    struct Texts {
        panel: Option<Rectangle>,
        texts: Vec<(f32, String)>,
    }
    impl Operation for Texts {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn container(
            &mut self,
            id: Option<&iced::advanced::widget::Id>,
            bounds: Rectangle,
            _viewport: &Rectangle,
        ) {
            if id.is_some_and(|id| {
                *id == iced::advanced::widget::Id::new(fyndyr::ui::shared::modal::MODAL_PANEL_ID)
            }) {
                self.panel = Some(bounds);
            }
        }
        fn text(
            &mut self,
            _id: Option<&iced::advanced::widget::Id>,
            bounds: Rectangle,
            text: &mut dyn Text,
        ) {
            if self
                .panel
                .is_some_and(|panel| panel.contains(bounds.center()))
            {
                self.texts.push((bounds.y, text.text().into_owned()));
            }
        }
        fn finish(&self) -> Outcome<()> {
            Outcome::None
        }
    }
    let mut renderer = futures::executor::block_on(<iced::Renderer as Headless>::new(
        RendererSettings::default(),
        Some("software"),
    ))
    .unwrap();
    let mut ui = UserInterface::build(view(model), WINDOW, Cache::new(), &mut renderer);
    let mut texts = Texts {
        panel: None,
        texts: Vec::new(),
    };
    ui.operate(&renderer, &mut texts);
    assert!(texts.panel.is_some(), "the Get Info panel is shown");
    texts.texts.sort_by(|a, b| a.0.total_cmp(&b.0));
    texts.texts
}

/// Returns the title: the topmost text of the panel that isn't the close glyph.
fn title(model: &Fyndyr) -> String {
    panel_texts(model)
        .into_iter()
        .map(|(_, text)| text)
        .find(|text| text.chars().count() > 1)
        .expect("a title")
}

#[test]
fn get_info_on_a_selected_file_is_titled_with_the_file() {
    let (_dir, docs) = folder();
    let mut model = model_in(&docs);
    select(&mut model, &["readme.txt"]);
    get_info(&mut model);
    assert_eq!(title(&model), "readme.txt");
}

#[test]
fn get_info_on_several_selected_files_is_titled_with_the_one_it_reports_on() {
    let (_dir, docs) = folder();
    let mut model = model_in(&docs);
    select(&mut model, &["notes.txt", "todo.txt"]);
    get_info(&mut model);
    let Some(InfoOverlay::Path(info)) = model.info_overlay.as_ref() else {
        panic!("a path info overlay");
    };
    let reported = info.entry.name().into_owned();
    assert!(reported == "notes.txt" || reported == "todo.txt");
    assert_eq!(title(&model), reported);
}

#[test]
fn get_info_with_nothing_selected_is_titled_with_the_folder() {
    let (_dir, docs) = folder();
    let mut model = model_in(&docs);
    get_info(&mut model);
    assert_eq!(title(&model), "docs");
}
