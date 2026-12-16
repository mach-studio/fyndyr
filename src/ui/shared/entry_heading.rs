use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::ui::fonts::semibold_text_font;
use crate::ui::icons::get_entry_icon_with_empty;
use crate::utils::{format_date_long, format_size};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, row, text};
use iced::{Element, Length, Padding, Widget};

pub fn entry_heading<'a>(entry: &'a FileSystemEntry, model: &'a Fyndyr) -> Element<'a, Message> {
    let name = entry.name().into_owned();

    row![
        column![get_entry_icon_with_empty(
            entry,
            model.trash_is_empty,
            model.folder_is_known_empty(&entry.path),
            32,
            32,
        )],
        column![
            row![
                text(name).font(semibold_text_font(model)).size(16),
                text(format_size(entry.metadata.as_ref().map_or(0, |m| m.size)))
                    .font(semibold_text_font(model))
                    .size(14)
                    .width(Length::Fill)
                    .align_x(Horizontal::Right),
            ],
            row![
                text("Modified:").size(12),
                text(format_date_long(
                    entry.metadata.as_ref().map_or(0, |m| m.modified)
                ))
                .size(12),
            ]
            .spacing(8.0),
        ]
    ]
    .spacing(12.0)
    .align_y(Vertical::Top)
    .padding(Padding::new(0.0).left(8.0).right(8.0))
    .boxed()
}
