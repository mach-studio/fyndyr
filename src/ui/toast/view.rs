use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::ui::fonts::{semibold_text_font, text_font, ICON_FONT};
use crate::ui::icons::{CLOSE_ICON, ERROR_ICON, INFO_ICON};
use crate::ui::jobs::view::job_view;
use crate::ui::shared::layers::no_layer;
use crate::ui::styles::{
    alert_icon_style, popup_close_button_style, popup_style, secondary_text_style,
};
use crate::ui::toast::state::{Toast, ToastKind};
use iced::alignment::Vertical;
use iced::widget::{bottom_right, button, column, container, row, text};
use iced::{Element, Length, Padding, Theme, Widget};

pub const NOTICE_WIDTH: f32 = 340.0;

/// Id of a toast's panel, so tests can find where it was laid out.
pub const TOAST_PANEL_ID: &str = "toast_panel";

/// Space kept clear of the footer's path and status bars.
const BOTTOM_MARGIN: f32 = 52.0;
const RIGHT_MARGIN: f32 = 16.0;

/// Returns running jobs, then toasts (newest at the bottom), over the window.
pub fn notices_overlay<'a>(model: &'a Fyndyr) -> Element<'a, Message> {
    if model.jobs.is_empty() && model.toasts.items().is_empty() {
        return no_layer();
    }

    let notices = column(
        model
            .jobs
            .items()
            .iter()
            .map(|job| job_view(job, model))
            .chain(
                model
                    .toasts
                    .items()
                    .iter()
                    .map(|toast| toast_view(toast, model)),
            ),
    )
    .spacing(8);

    bottom_right(notices)
        .padding(Padding::ZERO.right(RIGHT_MARGIN).bottom(BOTTOM_MARGIN))
        .boxed()
}

fn toast_view<'a>(toast: &'a Toast, model: &'a Fyndyr) -> Element<'a, Message> {
    let kind = toast.kind;
    let icon = text(match kind {
        ToastKind::Error => ERROR_ICON,
        ToastKind::Info => INFO_ICON,
    })
    .font(ICON_FONT)
    .size(18)
    .style(move |theme: &Theme| alert_icon_style(theme, kind == ToastKind::Error));

    let words = column![
        text(&toast.title).font(semibold_text_font(model)).size(13),
        text(&toast.body)
            .font(text_font(model))
            .size(12)
            .style(secondary_text_style),
    ]
    .spacing(2)
    .width(Length::Fill);

    container(
        row![
            icon,
            words,
            close_button(Message::DismissToast { id: toast.id })
        ]
        .spacing(10)
        .align_y(Vertical::Top),
    )
    .id(TOAST_PANEL_ID)
    .padding(12)
    .width(NOTICE_WIDTH)
    .style(popup_style)
    .boxed()
}

/// Returns the "×" in a toast or progress panel.
pub fn close_button<'a>(message: Message) -> Element<'a, Message> {
    button(text(CLOSE_ICON).font(ICON_FONT).size(14))
        .on_press(message)
        .padding(0)
        .style(popup_close_button_style)
        .boxed()
}
