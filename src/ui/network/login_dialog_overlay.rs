use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::hosts::connection::HostConnection;
use crate::hosts::credentials::Secret;
use crate::hosts::login_dialog_state::{LoginDialogState, LOGIN_PASSWORD_ID, LOGIN_USERNAME_ID};
use crate::ui::fonts::{semibold_text_font, text_font};
use crate::ui::icons::Icon;
use crate::ui::shared::modal::{sheet_modal, LOGIN_DIALOG_WIDTH};
use crate::ui::styles::{accent_button_style, error_banner_style, secondary_text_style};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, column, container, row, text, text_input, Space};
use iced::{Element, Length, Padding, Widget};

const HOST_ICON_SIZE: f32 = 64.0;
const HOST_ICON_SPACING: f32 = 16.0;

const LABEL_WIDTH: f32 = 72.0;
const LABEL_SPACING: f32 = 8.0;
const FIELD_HEIGHT_PADDING: f32 = 5.0;

const PROMPT_SIZE: f32 = 13.0;
const BODY_SIZE: f32 = 12.0;

const KEYS_REJECTED_HELP: &str =
    "SSH keys weren\u{2019}t accepted. Enter a password, or try a different username.";

/// Returns the login dialog, centered over the window so Cancel and Connect stay reachable on short windows.
pub fn login_dialog_overlay<'a>(
    model: &'a Fyndyr,
    dialog_state: &'a LoginDialogState,
) -> Element<'a, Message> {
    let connecting = matches!(
        model.host_connections.get(&dialog_state.host.ip),
        Some(HostConnection::Connecting { .. })
    );
    let can_connect = dialog_state.can_connect() && !connecting;
    let connect = can_connect.then_some(Message::ConnectHost);

    let prompt = text(dialog_state.prompt())
        .font(semibold_text_font(model))
        .size(PROMPT_SIZE);

    let mut intro = column![prompt].spacing(12).width(Length::Fill);

    // Why the dialog opened on its own: the keys didn't log in
    if dialog_state.keys_rejected {
        intro = intro.push(
            text(KEYS_REJECTED_HELP)
                .font(text_font(model))
                .size(BODY_SIZE)
                .style(secondary_text_style)
                .boxed(),
        );
    } else if let Some(err) = &dialog_state.error_message {
        intro = intro.push(
            container(text(err).font(text_font(model)).size(BODY_SIZE))
                .width(Length::Fill)
                .padding(Padding::new(8.0).left(10.0).right(10.0))
                .style(error_banner_style)
                .boxed(),
        );
    }

    // Return is handled with the other dialog keys, so it connects only once
    let username = text_input("Name", &dialog_state.username)
        .id(LOGIN_USERNAME_ID)
        .on_input(|u| Message::UpdateLoginUsername { username: u })
        .font(text_font(model))
        .size(13)
        .padding(FIELD_HEIGHT_PADDING)
        .width(Length::Fill);

    let password = text_input("Optional", dialog_state.password.as_str())
        .id(LOGIN_PASSWORD_ID)
        .on_input(|p| Message::UpdateLoginPassword {
            password: Secret(p),
        })
        .secure(true)
        .font(text_font(model))
        .size(13)
        .padding(FIELD_HEIGHT_PADDING)
        .width(Length::Fill);

    let fields = column![
        labelled_field(model, "Name:", username.boxed()),
        labelled_field(model, "Password:", password.boxed()),
    ]
    .spacing(8);

    let connect_label = if connecting {
        "Connecting\u{2026}"
    } else {
        "Connect"
    };
    let buttons = row![
        Space::new().width(Length::Fill),
        button(text("Cancel").font(text_font(model)).size(13))
            .on_press(Message::CloseLoginDialog)
            .style(button::secondary),
        button(text(connect_label).font(text_font(model)).size(13))
            .on_press_maybe(connect)
            .style(accent_button_style),
    ]
    .spacing(8)
    .align_y(Vertical::Center);

    let host_icon = Icon::Network
        .svg()
        .width(HOST_ICON_SIZE)
        .height(HOST_ICON_SIZE);

    let header = row![host_icon, intro]
        .spacing(HOST_ICON_SPACING)
        .align_y(Vertical::Top);

    sheet_modal(
        header.boxed(),
        fields.boxed(),
        Some(buttons.boxed()),
        LOGIN_DIALOG_WIDTH,
    )
}

/// Returns a right-aligned label beside its field, like Finder's sheets.
fn labelled_field<'a>(
    model: &'a Fyndyr,
    label: &'a str,
    field: Element<'a, Message>,
) -> Element<'a, Message> {
    row![
        text(label)
            .font(text_font(model))
            .size(13)
            .width(LABEL_WIDTH)
            .align_x(Horizontal::Right),
        field,
    ]
    .spacing(LABEL_SPACING)
    .align_y(Vertical::Center)
    .boxed()
}
