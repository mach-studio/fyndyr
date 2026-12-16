use futures::StreamExt;
use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::app::view::view;
use fyndyr::hosts::drive::Drive;
use fyndyr::services::persistence::layout::UiLayout;
use fyndyr::services::rename_state::RenameState;
use fyndyr::services::rename_target::RenameTarget;
use fyndyr::ui::confirm_dialog::state::ConfirmDialog;
use fyndyr::ui::events::is_quit_shortcut;
use fyndyr::ui::host::first_aid_sheet::FirstAidSheet;
use fyndyr::ui::shared::window_buttons::{
    shows_window_controls, HYPRLAND_SIGNATURE_VAR, WINDOW_CLOSE_BUTTON_ID,
};
use fyndyr::ui::sidebar::view::sidebar_view;
use iced::advanced::renderer::{Headless, Settings as RendererSettings, Style};
use iced::advanced::shell::{Bus, Waker};
use iced::advanced::widget::{operation::Outcome, Id, Operation};
use iced::keyboard::key::{Code, Physical};
use iced::keyboard::{Event::KeyPressed, Key, Location, Modifiers};
use iced::{mouse, Color, Point, Rectangle, Size, Task, Widget};
use iced_runtime::user_interface::{Cache, UserInterface};
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Instant;

const SIDEBAR_ID: &str = "sidebar_view";

fn actions(task: Task<Message>) -> Vec<iced_runtime::Action<Message>> {
    let mut out = Vec::new();
    if let Some(mut stream) = iced_runtime::task::into_stream(task) {
        futures::executor::block_on(async {
            while let Some(action) = stream.next().await {
                out.push(action);
            }
        });
    }
    out
}

fn outputs(task: Task<Message>) -> Vec<Message> {
    actions(task)
        .into_iter()
        .filter_map(|action| match action {
            iced_runtime::Action::Output(message) => Some(message),
            _ => None,
        })
        .collect()
}

fn exits(task: Task<Message>) -> bool {
    actions(task)
        .iter()
        .any(|action| matches!(action, iced_runtime::Action::Exit))
}

fn key(key: Key, physical: Code, modifiers: Modifiers) -> Message {
    Message::Event {
        event: iced::Event::Keyboard(KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key: Physical::Code(physical),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }),
    }
}

fn ctrl_q() -> Message {
    key(Key::Character("q".into()), Code::KeyQ, Modifiers::COMMAND)
}

fn quits(model: &mut Fyndyr, message: Message) -> bool {
    matches!(
        outputs(update(model, message)).as_slice(),
        [Message::ExitProgram]
    )
}

fn env(vars: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
    move |name| {
        vars.iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| OsString::from(value))
    }
}

#[test]
fn hyprland_is_detected_by_its_instance_signature() {
    let under_hyprland = shows_window_controls(env(&[(
        HYPRLAND_SIGNATURE_VAR,
        "12345abcdef_1700000000_123456789",
    )]));

    assert_eq!(under_hyprland, cfg!(target_os = "linux"));
}

#[test]
fn other_desktops_and_an_empty_signature_get_no_button() {
    assert!(!shows_window_controls(env(&[])));
    assert!(!shows_window_controls(env(&[(HYPRLAND_SIGNATURE_VAR, "")])));
    assert!(!shows_window_controls(env(&[
        ("XDG_CURRENT_DESKTOP", "GNOME"),
        ("WAYLAND_DISPLAY", "wayland-0"),
    ])));
}

#[test]
fn a_new_model_shows_no_button_until_startup_decides() {
    assert!(!Fyndyr::default().show_window_controls);
}

/// Returns where the containers named in `ids` were laid out.
struct FindContainers {
    ids: Vec<Id>,
    found: Vec<Option<Rectangle>>,
}

impl Operation for FindContainers {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle, _viewport: &Rectangle) {
        for (index, wanted) in self.ids.iter().enumerate() {
            if id == Some(wanted) {
                self.found[index] = Some(bounds);
            }
        }
    }

    fn finish(&self) -> Outcome<()> {
        Outcome::None
    }
}

fn renderer() -> iced::Renderer {
    futures::executor::block_on(<iced::Renderer as Headless>::new(
        RendererSettings::default(),
        Some("software"),
    ))
    .expect("a software renderer")
}

/// Lays out and draws `element` in software. Returns where the containers in `ids` went,
/// and the messages a click at the center of the first one sends.
struct Drawn {
    found: Vec<Option<Rectangle>>,
    clicked: Vec<Message>,
}

fn draw<'a>(
    model: &Fyndyr,
    element: impl Widget<Message, iced::Theme, iced::Renderer> + 'a,
    size: Size,
    ids: &[&'static str],
) -> Drawn {
    let mut renderer = renderer();
    let mut ui = UserInterface::build(element, size, Cache::new(), &mut renderer);
    let theme = model.settings.theme();
    ui.draw(
        &mut renderer,
        &theme,
        &Style {
            text_color: Color::WHITE,
        },
        mouse::Cursor::Unavailable,
    );
    let mut find = FindContainers {
        ids: ids.iter().map(|id| Id::new(id)).collect(),
        found: vec![None; ids.len()],
    };
    ui.operate(&renderer, &mut find);
    let _ = renderer.screenshot(
        Size::new(size.width as u32, size.height as u32),
        1.0,
        Color::BLACK,
    );

    let mut clicked = Vec::new();
    if let Some(Some(bounds)) = find.found.first() {
        let at = Point::new(bounds.x + 19.0, bounds.y + 19.0);
        let cursor = mouse::Cursor::Available(at);
        let mut bus = Bus::new();
        let _ = ui.update(
            &iced::window::Headless,
            &Waker::noop(),
            &[
                iced::Event::Mouse(mouse::Event::CursorMoved { position: at }),
                iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ],
            cursor,
            &mut renderer,
            &mut bus,
        );
        clicked = bus.into_iter().collect();
    }
    Drawn {
        found: find.found,
        clicked,
    }
}

fn under_hyprland(sidebar_width: f32) -> Fyndyr {
    let mut model = Fyndyr {
        show_window_controls: true,
        window_size: Size::new(860.0, 600.0),
        ..Fyndyr::default()
    };
    model.sidebar_width.set_width(sidebar_width);
    model
}

#[test]
fn the_button_is_drawn_only_under_hyprland() {
    let size = Size::new(860.0, 600.0);
    let model = under_hyprland(180.0);
    let drawn = draw(&model, view(&model), size, &[WINDOW_CLOSE_BUTTON_ID]);
    assert!(drawn.found[0].is_some());

    let model = Fyndyr {
        show_window_controls: false,
        ..under_hyprland(180.0)
    };
    let drawn = draw(&model, view(&model), size, &[WINDOW_CLOSE_BUTTON_ID]);
    assert_eq!(drawn.found[0], None);
}

#[test]
fn the_button_hides_with_the_sidebar() {
    let mut model = under_hyprland(180.0);
    model.sidebar_width.toggle();
    let drawn = draw(
        &model,
        view(&model),
        Size::new(860.0, 600.0),
        &[WINDOW_CLOSE_BUTTON_ID],
    );
    assert_eq!(drawn.found[0], None);
}

#[test]
fn clicking_the_button_quits_the_way_the_close_button_does() {
    let mut model = under_hyprland(180.0);
    let drawn = draw(
        &model,
        sidebar_view(&model),
        Size::new(860.0, 600.0),
        &[WINDOW_CLOSE_BUTTON_ID],
    );
    assert!(
        matches!(drawn.clicked.as_slice(), [Message::ExitProgram]),
        "{:?}",
        drawn.clicked
    );
    // Same message as the frame's close request; nothing running, so it exits
    assert!(exits(update(&mut model, Message::ExitProgram)));
}

#[test]
fn a_narrow_sidebar_cuts_the_button_off_and_stays_narrow() {
    for width in [10.0, 24.0, 60.0, 180.0] {
        let model = under_hyprland(width);
        let drawn = draw(
            &model,
            view(&model),
            Size::new(860.0, 600.0),
            &[SIDEBAR_ID, WINDOW_CLOSE_BUTTON_ID],
        );
        let sidebar = drawn.found[0].expect("the sidebar is drawn");
        let button = drawn.found[1].expect("the button is drawn");
        assert_eq!(sidebar.width, width, "the sidebar isn't made wider");
        assert!(
            button.x + button.width <= sidebar.x + sidebar.width,
            "{width}: the button ends inside the sidebar ({button:?})"
        );
    }
}

#[test]
fn quit_keeps_a_window_size_that_has_not_settled_yet() {
    let mut model = Fyndyr::default();
    let _ = update(
        &mut model,
        Message::WindowResized {
            size: Size::new(1000.0, 700.0),
        },
    );
    model.window_resized_at = Some(Instant::now());
    model.window_size = Size::new(1111.0, 777.0);
    assert!(exits(update(&mut model, Message::ExitProgram)));
    assert_eq!(model.saved_layout, Some(UiLayout::of(&model)));
    assert_eq!(model.saved_layout.unwrap().window_size, (1111, 777));
}

#[test]
fn quit_ends_a_divider_drag_where_it_is_and_keeps_it() {
    let mut model = Fyndyr::default();
    let _ = update(
        &mut model,
        Message::Event {
            event: iced::Event::Mouse(mouse::Event::CursorMoved {
                position: Point::new(600.0, 10.0),
            }),
        },
    );
    let _ = update(
        &mut model,
        Message::StartListColumnResize {
            column: fyndyr::ui::path::list::sort_column::EntriesSortColumn::Name,
        },
    );
    let _ = update(
        &mut model,
        Message::Event {
            event: iced::Event::Mouse(mouse::Event::CursorMoved {
                position: Point::new(650.0, 10.0),
            }),
        },
    );
    assert!(model.list_column_widths.is_resizing());
    assert!(quits(&mut model, ctrl_q()));
    assert!(exits(update(&mut model, Message::ExitProgram)));
    assert!(!model.list_column_widths.is_resizing());
    assert_eq!(model.saved_layout, Some(UiLayout::of(&model)));
}

#[test]
fn ctrl_q_quits() {
    assert!(quits(&mut Fyndyr::default(), ctrl_q()));
}

#[test]
fn ctrl_q_is_matched_by_the_key_not_the_letter_it_types() {
    let q = Physical::Code(Code::KeyQ);
    assert!(is_quit_shortcut(
        &Key::Character("q".into()),
        q,
        Modifiers::COMMAND
    ));
    // Cyrillic layout: the Q key types й
    assert!(is_quit_shortcut(
        &Key::Character("й".into()),
        q,
        Modifiers::COMMAND
    ));
    assert!(!is_quit_shortcut(
        &Key::Character("q".into()),
        q,
        Modifiers::empty()
    ));
    assert!(!is_quit_shortcut(
        &Key::Character("q".into()),
        q,
        Modifiers::COMMAND | Modifiers::SHIFT
    ));
}

#[test]
fn ctrl_q_quits_while_renaming() {
    let mut model = Fyndyr {
        rename_state: Some(RenameState {
            target: RenameTarget::Path(PathBuf::from("/tmp/x")),
            text: "x".to_string(),
        }),
        ..Fyndyr::default()
    };
    assert!(quits(&mut model, ctrl_q()));
}

#[test]
fn ctrl_q_quits_while_typing_a_search() {
    let mut model = Fyndyr::default();
    model.search.focused = true;
    assert!(quits(&mut model, ctrl_q()));
}

#[test]
fn ctrl_q_quits_over_a_context_menu() {
    let mut model = Fyndyr::default();
    let _ = update(
        &mut model,
        Message::OpenContextMenu {
            target: fyndyr::ui::context_menu::target::ContextMenuTarget::Background(
                fyndyr::file_systems::entry::FileSystemEntry::from_local(
                    std::env::temp_dir(),
                    std::fs::metadata(std::env::temp_dir()).unwrap(),
                ),
            ),
        },
    );
    assert!(model.context_menu_state.is_some());
    assert!(quits(&mut model, ctrl_q()));
}

#[test]
fn ctrl_q_quits_over_an_alert_and_a_finished_first_aid_sheet_but_not_a_running_one() {
    let mut alert = Fyndyr {
        confirm_dialog: Some(ConfirmDialog::empty_trash()),
        ..Fyndyr::default()
    };
    assert!(quits(&mut alert, ctrl_q()));

    let mut checking = Fyndyr {
        first_aid_sheet: Some(FirstAidSheet::running(Drive::default(), 1)),
        ..Fyndyr::default()
    };
    // While fsck runs, every key waits, Ctrl+Q too
    assert!(outputs(update(&mut checking, ctrl_q())).is_empty());
    if let Some(sheet) = &mut checking.first_aid_sheet {
        sheet.finish(Err("not checked".to_string()));
    }
    assert!(quits(&mut checking, ctrl_q()));
}

#[test]
fn ctrl_w_still_closes_and_plain_q_is_left_for_typing() {
    let mut model = Fyndyr::default();
    assert!(quits(
        &mut model,
        key(Key::Character("w".into()), Code::KeyW, Modifiers::COMMAND)
    ));
    let next = outputs(update(
        &mut model,
        key(Key::Character("q".into()), Code::KeyQ, Modifiers::empty()),
    ));
    assert!(next.is_empty());
}
