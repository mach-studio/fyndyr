//! Disk Utility's Info for the host view's selected volume: mount point, usage, file system and device.
use crate::app::message::{InfoMessage, Message};
use crate::app::model::Fyndyr;
use crate::hosts::disk_actions::device_path;
use crate::hosts::drive::Drive;
use crate::ui::fonts::{semibold_text_font, ICON_FONT};
use crate::ui::host::info::DriveInfo;
use crate::ui::icons::drive_icon;
use crate::ui::info::overlay::InfoOverlay;
use crate::ui::info::section::InfoSection;
use crate::ui::shared::info_row::info_row;
use crate::ui::shared::layers::no_layer;
use crate::ui::shared::modal::info_modal;
use crate::ui::shared::window_buttons::info_window_buttons;
use crate::ui::styles::{default_button_style, rule_style};
use crate::utils::format_size;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, column, container, row, rule, text};
use iced::{Element, Length, Padding, Widget};

pub fn drive_info_overlay<'a>(model: &'a Fyndyr) -> Element<'a, Message> {
    let Some(InfoOverlay::Drive(info)) = model.info_overlay.as_ref() else {
        return no_layer();
    };
    info_modal(
        info_window_buttons(info.drive.volume_label(), model),
        main_content(info, model),
        Message::NotImplemented {
            free_text: "drive info clicked".to_string(),
        },
    )
}

/// Returns Disk Utility's details, as label and value.
pub fn drive_info_rows(info: &DriveInfo) -> Vec<(&'static str, String)> {
    let drive = &info.drive;
    let unknown = drive.total_space == 0;
    let size = |bytes: u64| {
        if unknown {
            "Unknown".to_string()
        } else {
            format_size(bytes)
        }
    };
    vec![
        ("Kind:", kind(drive)),
        (
            "Mount Point:",
            if drive.unmounted || drive.mount_point.is_empty() {
                "Not mounted".to_string()
            } else {
                drive.mount_point.clone()
            },
        ),
        ("Capacity:", size(drive.total_space)),
        ("Available:", size(drive.available_space)),
        (
            "Used:",
            size(drive.total_space.saturating_sub(drive.available_space)),
        ),
        (
            "File System:",
            if drive.file_system.is_empty() {
                "Unknown".to_string()
            } else {
                drive.file_system.clone()
            },
        ),
    ]
}

/// Returns where the volume is and how it's attached.
pub fn drive_more_rows(info: &DriveInfo) -> Vec<(&'static str, String)> {
    let drive = &info.drive;
    vec![
        (
            "Device:",
            device_path(drive).unwrap_or_else(|| drive.device_id()),
        ),
        ("Connection:", connection(info)),
        ("Removable:", yes_no(drive.is_removable)),
        ("Mounted:", yes_no(!drive.unmounted)),
        ("Host:", info.host.clone()),
    ]
}

fn kind(drive: &Drive) -> String {
    let kind = drive.type_description();
    if kind.is_empty() {
        "Volume".to_string()
    } else {
        format!("{kind} Volume")
    }
}

fn connection(info: &DriveInfo) -> String {
    if !info.is_local {
        "Network (SFTP)".to_string()
    } else if info.drive.is_removable {
        "External".to_string()
    } else {
        "Internal".to_string()
    }
}

fn yes_no(value: bool) -> String {
    if value { "Yes" } else { "No" }.to_string()
}

fn main_content<'a>(info: &'a DriveInfo, model: &'a Fyndyr) -> Element<'a, Message> {
    let divider = || {
        row![rule::horizontal(0.25).style(rule_style)]
            .width(Length::Fill)
            .boxed()
    };
    container(
        column![
            heading(info, model),
            divider(),
            section(
                model,
                InfoSection::General,
                " General:",
                drive_info_rows(info)
            ),
            divider(),
            section(
                model,
                InfoSection::More,
                " More Info:",
                drive_more_rows(info)
            ),
            divider(),
            preview_section(info, model),
        ]
        .spacing(10),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(Padding::new(10.0))
    .boxed()
}

fn heading<'a>(info: &'a DriveInfo, model: &'a Fyndyr) -> Element<'a, Message> {
    let drive = &info.drive;
    row![
        drive_icon(drive).svg().width(32.0).height(32.0),
        column![
            text(drive.volume_label())
                .font(semibold_text_font(model))
                .size(16),
            text(if drive.total_space == 0 {
                drive.type_description()
            } else {
                format!(
                    "{} available of {}",
                    format_size(drive.available_space),
                    format_size(drive.total_space)
                )
            })
            .size(12),
        ]
        .spacing(2),
    ]
    .spacing(12.0)
    .align_y(Vertical::Center)
    .padding(Padding::new(0.0).left(8.0).right(8.0))
    .boxed()
}

fn section_toggle<'a>(
    model: &'a Fyndyr,
    section: InfoSection,
    title: &'a str,
) -> Element<'a, Message> {
    button(
        row![
            text(if model.info_sections.is_expanded(section) {
                "▼"
            } else {
                "▶"
            })
            .font(ICON_FONT)
            .size(14),
            text(title).font(semibold_text_font(model)).size(14),
        ]
        .spacing(8),
    )
    .on_press(Message::Info(InfoMessage::ToggleSection { section }))
    .width(Length::Fill)
    .style(default_button_style)
    .boxed()
}

fn section<'a>(
    model: &'a Fyndyr,
    section: InfoSection,
    title: &'a str,
    rows: Vec<(&'static str, String)>,
) -> Element<'a, Message> {
    let mut content = column![section_toggle(model, section, title)]
        .spacing(4)
        .align_x(Horizontal::Left);
    if model.info_sections.is_expanded(section) {
        for (label, value) in rows {
            content = content.push(info_row(label, value));
        }
    }
    container(content).boxed()
}

fn preview_section<'a>(info: &'a DriveInfo, model: &'a Fyndyr) -> Element<'a, Message> {
    let mut content = column![section_toggle(model, InfoSection::Preview, " Preview:")]
        .spacing(4)
        .align_x(Horizontal::Left);
    if model.info_sections.is_expanded(InfoSection::Preview) {
        content = content.push(
            container(drive_icon(&info.drive).svg().width(200.0).height(200.0))
                .width(Length::Fill)
                .height(Length::Shrink)
                .align_x(Horizontal::Center)
                .boxed(),
        );
    }
    container(content).boxed()
}
