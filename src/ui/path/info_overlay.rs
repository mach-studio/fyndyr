use crate::app::message::{InfoMessage, Message};
use crate::app::model::Fyndyr;
use crate::ui::fonts::{semibold_text_font, ICON_FONT};
use crate::ui::info::overlay::InfoOverlay;
use crate::ui::info::section::InfoSection;
use crate::ui::path::info::PathInfo;
use crate::ui::shared::entry_heading::entry_heading;
use crate::ui::shared::info_row::{format_dimensions, info_row};
use crate::ui::shared::info_sections::{
    info_general_section, info_preview_section, info_sharing_section,
};
use crate::ui::shared::layers::no_layer;
use crate::ui::shared::modal::info_modal;
use crate::ui::shared::window_buttons::info_window_buttons;
use crate::ui::styles::{default_button_style, rule_style};
use crate::utils::{format_date_long, with_commas};
use iced::alignment::Horizontal;
use iced::widget::{button, column, container, row, rule, text};
use iced::{Element, Length, Padding, Widget};

pub fn path_info_overlay<'a>(model: &'a Fyndyr) -> Element<'a, Message> {
    let Some(InfoOverlay::Path(info)) = model.info_overlay.as_ref() else {
        return no_layer();
    };

    info_modal(
        info_window_buttons(info.entry.name().into_owned(), model),
        main_content(info, model),
        Message::NotImplemented {
            free_text: "path info clicked".to_string(),
        },
    )
}

fn main_content<'a>(info: &'a PathInfo, model: &'a Fyndyr) -> Element<'a, Message> {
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
        .push(preview_section(info, model))
        .push(
            row![rule::horizontal(0.25).style(rule_style)]
                .width(Length::Fill)
                .boxed(),
        )
        .push(sharing_section(info, model));

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::new(10.0))
        .boxed()
}

fn general_section<'a>(info: &'a PathInfo, model: &'a Fyndyr) -> Element<'a, Message> {
    let mut content = column![].spacing(2).align_x(Horizontal::Left);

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
            .push(info_row("Kind:", info.entry.kind().to_string()))
            .push(info_general_section(&info.entry, &info.stats, model));
        if let Some(details) = &info.trash_details {
            match details {
                Ok(details) => {
                    content = content
                        .push(info_row(
                            "Original location:",
                            details.original_path.display().to_string(),
                        ))
                        .push(info_row(
                            "Deleted (local time):",
                            details.deletion_date.replace('T', " "),
                        ));
                }
                Err(error) => {
                    content = content.push(info_row("Trash metadata:", error.message.clone()));
                }
            }
        }
    }

    container(content).boxed()
}

fn more_section<'a>(info: &'a PathInfo, model: &'a Fyndyr) -> Element<'a, Message> {
    let mut content = column![].spacing(2).align_x(Horizontal::Left);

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
        if info.entry.is_real_dir() {
            content = content
                .push(info_row("Files:", with_commas(info.stats.files)))
                .push(info_row("Folders:", with_commas(info.stats.folders)))
                .push(info_row(
                    "Newest:",
                    format_date_long(info.stats.newest_modified),
                ))
                .push(info_row(
                    "Oldest:",
                    format_date_long(info.stats.oldest_modified),
                ));
        } else {
            if let Some(dimensions) = format_dimensions(&info.entry.path, model) {
                content = content.push(dimensions);
            }
        }
        content = content.push(info_row(
            "Last opened:",
            format_date_long(info.entry.metadata.as_ref().map_or(0, |m| m.accessed)),
        ));
    }

    container(content).boxed()
}

fn preview_section<'a>(info: &'a PathInfo, model: &'a Fyndyr) -> Element<'a, Message> {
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

fn sharing_section<'a>(info: &'a PathInfo, model: &'a Fyndyr) -> Element<'a, Message> {
    let mut content = column![].spacing(2).align_x(Horizontal::Left);

    content = content.push(
        button(
            row![
                text(if model.info_sections.is_expanded(InfoSection::Sharing) {
                    "▼"
                } else {
                    "▶"
                })
                .font(ICON_FONT)
                .size(14),
                text(" Sharing & Permissions:")
                    .font(semibold_text_font(model))
                    .size(14),
            ]
            .spacing(8),
        )
        .on_press(Message::Info(InfoMessage::ToggleSection {
            section: InfoSection::Sharing,
        }))
        .width(Length::Fill)
        .style(default_button_style)
        .boxed(),
    );

    if model.info_sections.is_expanded(InfoSection::Sharing) {
        content = content.push(info_sharing_section(&info.entry));
    }

    container(content).boxed()
}
