use futures::StreamExt;
use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::app::settings::Settings;
use fyndyr::app::update::update;
use fyndyr::ui::colors::FyndyrColor;
use fyndyr::ui::events::handle_event;
use fyndyr::ui::navigation::title::{folder_display_name, title_for, window_title};
use fyndyr::ui::sidebar::width::SidebarWidth;
use fyndyr::ui::surfaces::{selection_colors, Surfaces};
use iced::keyboard::{Key, Modifiers};
use iced::Event;
use std::path::Path;

fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Keyboard(iced::keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: iced::keyboard::key::Physical::Unidentified(
            iced::keyboard::key::NativeCode::Unidentified,
        ),
        location: iced::keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    })
}

fn messages(model: &mut Fyndyr, event: Event) -> Vec<Message> {
    let task = handle_event(model, event);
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

fn focus(focused: bool) -> Event {
    Event::Window(if focused {
        iced::window::Event::Focused
    } else {
        iced::window::Event::Unfocused
    })
}

#[test]
fn the_window_starts_focused_and_tracks_focus_events() {
    let mut model = Fyndyr::default();
    assert!(model.window_focused);
    assert!(messages(&mut model, focus(false)).is_empty());
    assert!(!model.window_focused);
    assert!(messages(&mut model, focus(true)).is_empty());
    assert!(model.window_focused);
}

#[test]
fn an_unfocused_window_uses_a_neutral_selection() {
    let theme = Settings::default().theme();
    let (fill, ink) = selection_colors(&theme, true);
    assert_eq!(fill, FyndyrColor::FYNDYR_BLUE);
    assert_eq!(ink, FyndyrColor::WHITE);
    let (fill, ink) = selection_colors(&theme, false);
    let surfaces = Surfaces::of(&theme);
    assert_eq!(fill, surfaces.sidebar_selection);
    assert_eq!(ink, surfaces.text);
    assert_ne!(fill, FyndyrColor::FYNDYR_BLUE);
}

#[test]
fn command_alt_s_hides_and_restores_the_sidebar_width() {
    let mut model = Fyndyr::default();
    model.sidebar_width.set_width(260.0);
    assert!((model.sidebar_width.layout_width() - 260.0).abs() < f32::EPSILON);
    assert!(matches!(
        messages(
            &mut model,
            press(
                Key::Character("s".into()),
                Modifiers::COMMAND | Modifiers::ALT
            )
        )
        .as_slice(),
        [Message::ToggleSidebar]
    ));
    let _ = update(&mut model, Message::ToggleSidebar);
    assert!(model.sidebar_width.is_hidden());
    assert_eq!(model.sidebar_width.layout_width(), 0.0);
    assert!((model.sidebar_width.width() - 260.0).abs() < f32::EPSILON);
    let _ = update(&mut model, Message::ToggleSidebar);
    assert!(!model.sidebar_width.is_hidden());
    assert!((model.sidebar_width.layout_width() - 260.0).abs() < f32::EPSILON);
}

#[test]
fn toggling_from_the_default_width_round_trips() {
    let mut width = SidebarWidth::default();
    let kept = width.width();
    width.toggle();
    assert_eq!(width.layout_width(), 0.0);
    assert!((width.width() - kept).abs() < f32::EPSILON);
    width.toggle();
    assert!((width.layout_width() - kept).abs() < f32::EPSILON);
}

#[test]
fn hiding_the_sidebar_widens_the_toolbar() {
    let mut model = Fyndyr::default();
    model.window_size.width = 800.0;
    let shown = fyndyr::ui::navigation::layout::for_model(&model);
    model.sidebar_width.toggle();
    let hidden = fyndyr::ui::navigation::layout::for_model(&model);
    assert!(hidden.search > shown.search);
    assert_eq!(model.sidebar_width.layout_width(), 0.0);
}

#[test]
fn the_window_and_toolbar_title_are_the_folder_name() {
    assert_eq!(
        folder_display_name(Path::new("/example/Downloads")),
        "Downloads"
    );
    assert_eq!(folder_display_name(Path::new("/")), "/");
    let mut model = Fyndyr {
        active_entry: fyndyr::file_systems::entry::FileSystemEntry::new(
            Path::new("/example/Downloads").to_path_buf(),
            None,
        ),
        ..Default::default()
    };
    assert_eq!(title_for(&model).description, "Downloads");
    assert_eq!(title_for(&model).tooltip, "/example/Downloads");
    assert_eq!(window_title(&model), "Downloads");
    model.selected_sidebar = fyndyr::ui::sidebar::selection::SidebarSelection::Network;
    assert_eq!(window_title(&model), "Network");
}
