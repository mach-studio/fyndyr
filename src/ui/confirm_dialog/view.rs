use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::ui::confirm_dialog::state::ConfirmDialog;
use crate::ui::fonts::{semibold_text_font, text_font, ICON_FONT};
use crate::ui::icons::ERROR_ICON;
use crate::ui::shared::opaque::opaque;
use crate::ui::styles::{
    accent_button_style, alert_icon_style, backdrop_style, popup_style, secondary_text_style,
};
use iced::alignment::Horizontal;
use iced::widget::{button, center, column, row, text};
use iced::{Element, Length, Theme, Widget};

const DIALOG_WIDTH: f32 = 300.0;

/// Id of the dialog's panel, so tests can find where it was laid out.
pub const CONFIRM_PANEL_ID: &str = "confirm_dialog_panel";

pub fn confirm_dialog_overlay<'a>(
    dialog: &'a ConfirmDialog,
    model: &'a Fyndyr,
) -> Element<'a, Message> {
    let destructive = dialog.destructive;
    let warning = text(ERROR_ICON)
        .font(ICON_FONT)
        .size(36)
        .style(move |theme: &Theme| alert_icon_style(theme, destructive));

    let buttons = row![
        button(text("Cancel").font(text_font(model)).size(13))
            .on_press(Message::ConfirmDialogCancelled)
            .style(button::secondary),
        button(text(&dialog.confirm_label).font(text_font(model)).size(13))
            .on_press(Message::ConfirmDialogAccepted)
            .style(if dialog.destructive {
                button::danger
            } else {
                accent_button_style
            }),
    ]
    .spacing(8);

    let panel = iced::widget::container(
        column![
            warning,
            text(&dialog.title)
                .font(semibold_text_font(model))
                .size(14)
                .align_x(Horizontal::Center),
            text(&dialog.message)
                .font(text_font(model))
                .size(12)
                .align_x(Horizontal::Center)
                .style(secondary_text_style),
            buttons,
        ]
        .spacing(12)
        .align_x(Horizontal::Center),
    )
    .id(CONFIRM_PANEL_ID)
    .padding(20)
    .width(DIALOG_WIDTH)
    .style(popup_style);

    // Swallows clicks outside the dialog
    opaque(
        center(panel)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(backdrop_style),
    )
    .boxed()
}
