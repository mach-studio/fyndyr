//! Compact history controls for the Host and Network toolbars.
use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::ui::fonts::ICON_FONT;
use crate::ui::icons::{BACK_ARROW_ICON, FORWARD_ARROW_ICON};
use crate::ui::navigation::content::{TOOLBAR_BUTTON_SIZE, TOOLBAR_ICON_SIZE};
use crate::ui::styles::{grouped_buttons_style, toolbar_button_style};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, container, row, text};
use iced::{Element, Length, Padding, Widget};

pub fn history_buttons(model: &Fyndyr) -> Element<'_, Message> {
    let back = model.forward_history.can_back().then_some(Message::GoBack);
    let forward = model
        .forward_history
        .can_forward()
        .then_some(Message::GoForward);

    container(row![
        history_button(BACK_ARROW_ICON, back),
        history_button(FORWARD_ARROW_ICON, forward),
    ])
    .padding(Padding::new(1.0).left(3.0).right(3.0))
    .style(grouped_buttons_style)
    .boxed()
}

fn history_button<'a>(icon: char, message: Option<Message>) -> Element<'a, Message> {
    button(
        text(icon)
            .font(ICON_FONT)
            .size(TOOLBAR_ICON_SIZE)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
    )
    .width(TOOLBAR_BUTTON_SIZE)
    .height(TOOLBAR_BUTTON_SIZE)
    .on_press_maybe(message)
    .style(toolbar_button_style)
    .boxed()
}
