use crate::app::message::{InfoMessage, Message};
use crate::app::model::Fyndyr;
use crate::ui::fonts::{semibold_text_font, ICON_FONT};
use crate::ui::info::overlay::InfoOverlay;
use crate::ui::info::section::InfoSection;
use crate::ui::shared::entry_heading::entry_heading;
use crate::ui::shared::info_row::info_row;
use crate::ui::shared::info_sections::info_preview_section;
use crate::ui::shared::layers::no_layer;
use crate::ui::shared::modal::info_modal;
use crate::ui::shared::window_buttons::info_window_buttons;
use crate::ui::styles::{default_button_style, rule_style};
use crate::ui::trash::info::TrashInfo;
use crate::utils::{format_date_long, format_known_date_long, format_size, with_commas};
use iced::alignment::Horizontal;
use iced::widget::{button, column, container, row, rule, text};
use iced::{Element, Length, Padding, Widget};

pub fn trash_info_overlay<'a>(model: &'a Fyndyr) -> Element<'a, Message> {
    let Some(InfoOverlay::Trash(info)) = model.info_overlay.as_ref() else {
        return no_layer();
    };

    info_modal(
        info_window_buttons("Trash".to_string(), model),
        main_content(info, model),
        Message::NotImplemented {
            free_text: "trash info clicked".to_string(),
        },
    )
}

fn main_content<'a>(info: &'a TrashInfo, model: &'a Fyndyr) -> Element<'a, Message> {
    let mut content = column![].spacing(10).padding(Padding::new(0.0));

    content = content
        .push(entry_heading(&info.entry, model))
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
        .push(preview_section(info, model));

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::new(10.0))
        .boxed()
}

fn general_section<'a>(info: &'a TrashInfo, model: &'a Fyndyr) -> Element<'a, Message> {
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
        content = content
            .push(info_row("Kind:", "Trash"))
            .push(info_row(
                "Size:",
                format!(
                    "{} bytes  ({} on disk) for {} item{}",
                    with_commas(info.stats.total_size),
                    format_size(info.stats.total_size),
                    info.stats.folders + info.stats.files,
                    if info.stats.folders + info.stats.files == 1 {
                        ""
                    } else {
                        "s"
                    }
                ),
            ))
            .push(info_row(
                "Created:",
                format_known_date_long(info.entry.metadata.as_ref().and_then(|m| m.created)),
            ))
            .push(info_row(
                "Modified:",
                format_date_long(info.entry.metadata.as_ref().map_or(0, |m| m.modified)),
            ))
    }

    container(content).boxed()
}

fn more_section<'a>(info: &'a TrashInfo, model: &'a Fyndyr) -> Element<'a, Message> {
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
            .push(info_row("Files:", with_commas(info.stats.files)))
            .push(info_row("Folders:", with_commas(info.stats.folders)))
            .push(info_row(
                "Oldest:",
                format_date_long(info.stats.oldest_modified),
            ))
            .push(info_row(
                "Newest:",
                format_date_long(info.stats.newest_modified),
            ));
    }

    container(content).boxed()
}

fn preview_section<'a>(info: &'a TrashInfo, model: &'a Fyndyr) -> Element<'a, Message> {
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
        content = content.push(info_preview_section(&info.entry, model));
    }

    container(content).boxed()
}
