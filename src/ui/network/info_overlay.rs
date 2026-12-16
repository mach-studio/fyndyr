use crate::app::message::{InfoMessage, Message};
use crate::app::model::Fyndyr;
use crate::ui::fonts::{semibold_text_font, ICON_FONT};
use crate::ui::icons::Icon;
use crate::ui::info::overlay::InfoOverlay;
use crate::ui::info::section::InfoSection;
use crate::ui::network::info::NetworkInfo;
use crate::ui::shared::info_row::info_row;
use crate::ui::shared::layers::no_layer;
use crate::ui::shared::modal::info_modal;
use crate::ui::shared::window_buttons::info_window_buttons;
use crate::ui::styles::{default_button_style, rule_style};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, column, container, row, rule, text};
use iced::{Element, Length, Padding, Widget};

pub fn network_info_overlay<'a>(model: &'a Fyndyr) -> Element<'a, Message> {
    let Some(InfoOverlay::Network(info)) = model.info_overlay.as_ref() else {
        return no_layer();
    };

    info_modal(
        info_window_buttons("Network".to_string(), model),
        main_content(info, model),
        Message::NotImplemented {
            free_text: "network info clicked".to_string(),
        },
    )
}

fn main_content<'a>(info: &'a NetworkInfo, model: &'a Fyndyr) -> Element<'a, Message> {
    let mut content = column![].spacing(10);

    content = content
        .push(heading(model))
        .push(
            row![rule::horizontal(0.25).style(rule_style)]
                .width(Length::Fill)
                .boxed(),
        )
        .push(general_section(info, model))
        .push(
            row![rule::horizontal(0.25).style(rule_style)]
                .width(Length::Fill)
                .boxed(),
        )
        .push(preview_section(model));

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::new(10.0))
        .boxed()
}

fn heading(model: &Fyndyr) -> Element<'static, Message> {
    row![
        column![Icon::Network.svg().width(32.0).height(32.0)],
        column![row![text("Network")
            .font(semibold_text_font(model))
            .size(16),],]
    ]
    .spacing(12.0)
    .align_y(Vertical::Center)
    .padding(Padding::new(0.0).left(8.0).right(8.0))
    .boxed()
}

fn general_section<'a>(info: &'a NetworkInfo, model: &'a Fyndyr) -> Element<'a, Message> {
    let mut content = column![].spacing(4).align_x(Horizontal::Left);

    content = content.push(
        button(
            row![
                text(if model.info_sections.is_expanded(InfoSection::General) {
                    "▼"
                } else {
                    "▶"
                })
                .font(ICON_FONT)
                .size(14),
                text(" General:").font(semibold_text_font(model)).size(14),
            ]
            .spacing(8),
        )
        .on_press(Message::Info(InfoMessage::ToggleSection {
            section: InfoSection::General,
        }))
        .width(Length::Fill)
        .style(default_button_style)
        .boxed(),
    );

    if model.info_sections.is_expanded(InfoSection::General) {
        content = content.push(info_row("Kind:", info.kind.clone()));
    }

    container(content).boxed()
}

fn preview_section<'a>(model: &'a Fyndyr) -> Element<'a, Message> {
    let mut content = column![].spacing(2).align_x(Horizontal::Left);

    content = content.push(
        button(
            row![
                text(if model.info_sections.is_expanded(InfoSection::Preview) {
                    "▼"
                } else {
                    "▶"
                })
                .font(ICON_FONT)
                .size(14),
                text("Preview:").font(semibold_text_font(model)).size(14),
            ]
            .spacing(8),
        )
        .on_press(Message::Info(InfoMessage::ToggleSection {
            section: InfoSection::Preview,
        }))
        .width(Length::Fill)
        .style(default_button_style)
        .boxed(),
    );

    if model.info_sections.is_expanded(InfoSection::Preview) {
        content = content
            .push(
                container(Icon::Network.svg())
                    .width(Length::Fill)
                    .height(Length::Shrink)
                    .padding(Padding::new(0.0).left(50.0).right(50.0))
                    .align_x(Horizontal::Center)
                    .boxed(),
            )
            .width(Length::Fill);
    }

    container(content).boxed()
}
