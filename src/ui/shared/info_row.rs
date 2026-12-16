use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::ui::icons::FOLDER_SEPARATOR_ICON;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{row, text};
use iced::{Element, Widget};
use image::ImageReader;
use std::path::{Path, PathBuf};

pub fn info_row(label: &str, value: impl Into<String>) -> Element<'_, Message> {
    row![
        text(label).size(12).width(90).align_x(Horizontal::Right),
        text(value.into()).size(12).align_x(Horizontal::Left)
    ]
    .spacing(10)
    .boxed()
}

pub fn format_ancestry<'a>(path: &'a Path, model: &'a Fyndyr) -> Element<'a, Message> {
    // A root (`/`) has no parent; it sits on the computer itself
    let display_path = path.parent().unwrap_or(path);

    let components: Vec<String> = display_path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();

    let host_name = model
        .active_host()
        .map(|h| h.name.clone())
        .unwrap_or_default();

    let mut where_row = row![].align_y(Vertical::Center);

    for (i, component) in components.iter().enumerate() {
        if i == 0 {
            where_row = where_row.push(text(host_name.clone()).size(12));
        } else {
            where_row = where_row.push(
                text(FOLDER_SEPARATOR_ICON)
                    .color(model.settings.theme().palette().background.weak.text)
                    .size(6),
            );
            where_row = where_row.push(text(component.clone()).size(12));
        }
    }

    row![
        text("Where:").size(12).width(90).align_x(Horizontal::Right),
        where_row.spacing(4).wrap(),
    ]
    .spacing(10)
    .boxed()
}

pub fn format_dimensions<'a>(
    path: &'a PathBuf,
    _model: &'a Fyndyr,
) -> Option<Element<'a, Message>> {
    let (width, height) = ImageReader::open(path).ok()?.into_dimensions().ok()?;

    Some(
        row![
            text("Dimensions:")
                .size(12)
                .width(90)
                .align_x(Horizontal::Right),
            text(format!("{width} × {height}")).size(12),
        ]
        .spacing(10)
        .boxed(),
    )
}
