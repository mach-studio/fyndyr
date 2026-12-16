use futures::StreamExt;
use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::ui::events::handle_event;
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::Event;
use iced_runtime::task::into_stream;

fn character(text: &str) -> Key {
    Key::Character(text.into())
}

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
    if let Some(mut stream) = into_stream(task) {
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

fn open_about() -> Fyndyr {
    let mut model = Fyndyr::default();
    let _ = update(&mut model, Message::OpenAbout);
    assert!(model.about_open);
    model
}

#[test]
fn cmd_shift_a_opens_about() {
    let mut model = Fyndyr::default();
    assert!(matches!(
        messages(
            &mut model,
            press(character("A"), Modifiers::COMMAND | Modifiers::SHIFT)
        )
        .as_slice(),
        [Message::OpenAbout]
    ));
    assert!(matches!(
        messages(
            &mut model,
            press(character("a"), Modifiers::COMMAND | Modifiers::SHIFT)
        )
        .as_slice(),
        [Message::OpenAbout]
    ));
}

#[test]
fn escape_and_command_period_close_about() {
    let mut model = open_about();
    assert!(matches!(
        messages(
            &mut model,
            press(Key::Named(Named::Escape), Modifiers::empty())
        )
        .as_slice(),
        [Message::CloseAbout]
    ));
    assert!(matches!(
        messages(&mut model, press(character("."), Modifiers::COMMAND)).as_slice(),
        [Message::CloseAbout]
    ));
    let _ = update(&mut model, Message::CloseAbout);
    assert!(!model.about_open);
}

#[test]
fn other_keys_do_nothing_while_about_is_open() {
    let mut model = open_about();
    assert!(messages(&mut model, press(character("n"), Modifiers::COMMAND)).is_empty());
    assert!(model.about_open);
}

#[test]
fn a_confirm_alert_still_takes_escape_first() {
    use fyndyr::ui::confirm_dialog::state::ConfirmDialog;
    let mut model = open_about();
    model.confirm_dialog = Some(ConfirmDialog::empty_trash());
    assert!(matches!(
        messages(
            &mut model,
            press(Key::Named(Named::Escape), Modifiers::empty())
        )
        .as_slice(),
        [Message::ConfirmDialogCancelled]
    ));
}
