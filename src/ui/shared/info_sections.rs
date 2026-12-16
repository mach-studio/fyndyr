use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::services::operations::folder_stats::results::FolderStatsResults;
use crate::ui::icons::get_entry_icon_with_empty;
use crate::ui::shared::info_access_string::info_access_string;
use crate::ui::shared::info_row::{format_ancestry, info_row};
use crate::ui::styles::text_preview_style;
use crate::utils::{format_date_long, format_known_date_long, format_size, with_commas};
use iced::alignment::Horizontal;
use iced::widget::image;
use iced::widget::{column, container, scrollable, text};
use iced::Padding;
use iced::{Element, Length, Widget};

pub fn info_general_section<'a>(
    entry: &'a FileSystemEntry,
    stats: &'a FolderStatsResults,
    model: &'a Fyndyr,
) -> Element<'a, Message> {
    let mut content = column![].spacing(2).align_x(Horizontal::Left);

    if entry.is_real_dir() {
        content = content
            .push(info_row(
                "Size:",
                format!(
                    "{} bytes  ({} on disk)",
                    with_commas(stats.total_size),
                    format_size(stats.total_size)
                ),
            ))
            .push(format_ancestry(&entry.path, model))
            .push(info_row(
                "Created:",
                format_known_date_long(entry.metadata.as_ref().and_then(|m| m.created)),
            ))
            .push(info_row(
                "Modified:",
                format_date_long(entry.metadata.as_ref().map_or(0, |m| m.modified)),
            ));
    } else {
        content = content
            .push(info_row(
                "Size:",
                format!(
                    "{} bytes  ({} on disk)",
                    with_commas(entry.metadata.as_ref().map_or(0, |m| m.size)),
                    format_size(entry.metadata.as_ref().map_or(0, |m| m.size))
                ),
            ))
            .push(format_ancestry(&entry.path, model))
            .push(info_row(
                "Created:",
                format_known_date_long(entry.metadata.as_ref().and_then(|m| m.created)),
            ))
            .push(info_row(
                "Modified:",
                format_date_long(entry.metadata.as_ref().map_or(0, |m| m.modified)),
            ));
    }

    container(content).boxed()
}

/// Returns whether cached text is previewed for `entry` in Get Info and column view:
/// text-kind files, and other files whose start was read and is plain text.
fn shows_text(entry: &FileSystemEntry, model: &Fyndyr) -> bool {
    entry.kind().is_ascii() || model.text_pages.contains(&entry.path)
}

pub fn info_preview_section<'a>(
    entry: &'a FileSystemEntry,
    model: &'a Fyndyr,
) -> Element<'a, Message> {
    let mut content = column![].spacing(2).align_x(Horizontal::Left);

    if let Some(handle) = model.image_cache.get(&entry.path) {
        content = content.push(
            scrollable(
                container(
                    image(handle.handle.clone())
                        .width(Length::Fill)
                        .height(Length::Shrink),
                )
                .width(Length::Fill)
                .align_x(Horizontal::Center),
            )
            .width(Length::Fill)
            .height(500.0)
            .boxed(),
        );
    } else if let Some(preview) = model
        .text_cache
        .get(&entry.path)
        .filter(|_| shows_text(entry, model))
    {
        content = content.push(
            scrollable(
                container(
                    text(preview)
                        .size(10)
                        .width(Length::Fill)
                        .height(Length::Shrink),
                )
                .width(Length::Fill)
                .padding(Padding::new(5.0))
                .align_x(Horizontal::Center)
                .style(text_preview_style),
            )
            .width(Length::Fill)
            .height(300.0)
            .boxed(),
        );
    } else {
        content = content.push(
            container(get_entry_icon_with_empty(
                entry,
                model.trash_is_empty,
                model.folder_is_known_empty(&entry.path),
                256,
                Length::Shrink,
            ))
            .width(Length::Fill)
            .align_x(Horizontal::Center)
            .boxed(),
        );
    }

    container(content).boxed()
}

pub fn info_sharing_section<'a>(entry: &'a FileSystemEntry) -> Element<'a, Message> {
    let mut content = column![].spacing(2).align_x(Horizontal::Left);

    content = content
        .push(info_row(
            "me:",
            info_access_string((entry.metadata.as_ref().map_or(0, |m| m.permissions) >> 6) & 0x7),
        ))
        .push(info_row(
            "staff:",
            info_access_string((entry.metadata.as_ref().map_or(0, |m| m.permissions) >> 3) & 0x7),
        ))
        .push(info_row(
            "everyone:",
            info_access_string(entry.metadata.as_ref().map_or(0, |m| m.permissions) & 0x7),
        ));

    container(content).boxed()
}
