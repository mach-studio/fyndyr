use crate::app::message::{InfoMessage, Message};
use crate::app::model::Fyndyr;
use crate::hosts::host::Host;
use crate::ui::fonts::{semibold_text_font, ICON_FONT};
use crate::ui::host::info::HostInfo;
use crate::ui::icons::Icon;
use crate::ui::info::overlay::InfoOverlay;
use crate::ui::info::section::InfoSection;
use crate::ui::shared::info_row::info_row;
use crate::ui::shared::layers::no_layer;
use crate::ui::shared::modal::info_modal;
use crate::ui::shared::window_buttons::info_window_buttons;
use crate::ui::styles::{default_button_style, rule_style};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, column, container, row, rule, text};
use iced::{Element, Length, Padding, Widget};

pub fn host_info_overlay<'a>(model: &'a Fyndyr) -> Element<'a, Message> {
    let Some(InfoOverlay::Host(info)) = model.info_overlay.as_ref() else {
        return no_layer();
    };

    info_modal(
        info_window_buttons(info.host.clone(), model),
        main_content(info, model),
        Message::NotImplemented {
            free_text: "host info clicked".to_string(),
        },
    )
}

fn main_content<'a>(info: &'a HostInfo, model: &'a Fyndyr) -> Element<'a, Message> {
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
        .push(more_section(info, model))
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
    let host = model.active_host().unwrap_or(&Host::local()).clone();
    row![
        column![Icon::Host.svg().width(32.0).height(32.0)],
        column![row![text(host.name)
            .font(semibold_text_font(model))
            .size(16),],]
    ]
    .spacing(12.0)
    .align_y(Vertical::Center)
    .padding(Padding::new(0.0).left(8.0).right(8.0))
    .boxed()
}

fn general_section<'a>(info: &'a HostInfo, model: &'a Fyndyr) -> Element<'a, Message> {
    let mut content = column![].spacing(4).align_x(Horizontal::Left);

    let expanded = model.info_sections.is_expanded(InfoSection::General);

    content = content.push(
        button(
            row![
                text(if expanded { "▼" } else { "▶" })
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
        content = content
            .push(info_row("Kind:", "Host"))
            .push(info_row("Hostname:", info.host.clone()))
            .push(info_row("Architecture:", info.architecture.clone()))
            .push(info_row("Cores:", info.cores.clone()))
            .push(info_row("Total memory:", info.total_memory.clone()));
    }

    container(content).boxed()
}

fn more_section<'a>(info: &'a HostInfo, model: &'a Fyndyr) -> Element<'a, Message> {
    let mut content = column![].spacing(4).align_x(Horizontal::Left);

    content = content.push(
        button(
            row![
                text(if model.info_sections.is_expanded(InfoSection::More) {
                    "▼"
                } else {
                    "▶"
                })
                .font(ICON_FONT)
                .size(14),
                text(" More Info:").font(semibold_text_font(model)).size(14),
            ]
            .spacing(8),
        )
        .on_press(Message::Info(InfoMessage::ToggleSection {
            section: InfoSection::More,
        }))
        .width(Length::Fill)
        .style(default_button_style)
        .boxed(),
    );

    if model.info_sections.is_expanded(InfoSection::More) {
        content = content
            .push(info_row("OS version:", info.os.clone()))
            .push(info_row("Kernel:", info.kernel.clone()))
            .push(info_row("Used memory:", info.used_memory.clone()))
            .push(info_row("Last boot:", info.boot_time.clone()))
            .push(info_row("Up time:", info.uptime.clone()));
    }

    container(content).boxed()
}

fn preview_section(model: &Fyndyr) -> Element<'_, Message> {
    let mut content = column![].spacing(4).align_x(Horizontal::Left);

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
                text(" Preview:").font(semibold_text_font(model)).size(14),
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
                container(Icon::Host.svg())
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
