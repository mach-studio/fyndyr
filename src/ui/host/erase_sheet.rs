use crate::app::message::{DiskMessage, Message};
use crate::app::model::Fyndyr;
use crate::hosts::drive::Drive;
use crate::hosts::erase::{
    default_format, volume_name, EraseFormat, EraseRequest, EraseScheme, EraseTools,
};
use crate::hosts::erase_identity::EraseIdentity;
use crate::ui::fonts::{semibold_text_font, text_font};
use crate::ui::icons::drive_icon;
use crate::ui::shared::modal::{sheet_modal, ERASE_SHEET_WIDTH};
use crate::ui::styles::{alert_icon_style, secondary_text_style};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, column, pick_list, row, text, text_input, Space};
use iced::{Element, Length, Theme, Widget};

pub const ERASE_NAME_ID: &str = "erase-name";

const ICON_SIZE: f32 = 64.0;
const LABEL_WIDTH: f32 = 64.0;

/// What the Erase sheet shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EraseSheet {
    pub drive: Drive,
    pub name: String,
    pub format: EraseFormat,
    pub scheme: EraseScheme,
    /// Every common format (exFAT, FAT32, ext4, NTFS).
    pub formats: Vec<EraseFormat>,
    pub schemes: Vec<EraseScheme>,
    /// Which formats this computer can make right now.
    pub tools: EraseTools,
}

impl EraseSheet {
    /// Returns the sheet for `drive`, with its current name and the best available format.
    /// Lists every common format; Erase stays disabled if the chosen format's mkfs is missing.
    pub fn new(drive: Drive, tools: &EraseTools) -> Self {
        let formats = tools.formats();
        let format = default_format(tools).unwrap_or(EraseFormat::ExFat);
        Self {
            name: drive.volume_label(),
            drive,
            format,
            scheme: EraseScheme::LeaveAsIs,
            formats,
            schemes: tools.schemes(),
            tools: *tools,
        }
    }

    /// Returns whether the chosen format's mkfs is installed.
    pub fn can_make_format(&self) -> bool {
        self.tools.can_make(self.format)
    }

    /// Returns the name the volume will get.
    pub fn volume_name(&self) -> String {
        volume_name(&self.name, self.format)
    }

    /// Returns the choices, for the drive `identity` says it is now.
    pub fn request(&self, identity: EraseIdentity) -> EraseRequest {
        EraseRequest {
            drive: self.drive.clone(),
            name: self.name.clone(),
            format: self.format,
            scheme: self.scheme,
            identity: Box::new(identity),
        }
    }
}

pub fn erase_sheet_overlay<'a>(sheet: &'a EraseSheet, model: &'a Fyndyr) -> Element<'a, Message> {
    let label = sheet.drive.volume_label();
    let erase = || Message::Disk(DiskMessage::EraseSubmit);

    let title = text(format!("Erase \u{201c}{label}\u{201d}?"))
        .font(semibold_text_font(model))
        .size(14);
    let explanation = text(format!(
        "Erasing \u{201c}{label}\u{201d} will permanently delete all data stored on it, and \
         can\u{2019}t be undone. Enter a name, choose a format and a scheme, and click Erase."
    ))
    .font(text_font(model))
    .size(12)
    .style(secondary_text_style);

    let name = text_input("Untitled", &sheet.name)
        .id(ERASE_NAME_ID)
        .on_input(|name| Message::Disk(DiskMessage::EraseName(name)))
        .on_submit(erase())
        .font(text_font(model))
        .size(13)
        .padding(5)
        .width(Length::Fill);

    let format = pick_list(
        Some(sheet.format),
        sheet.formats.clone(),
        |format: &EraseFormat| format.to_string(),
    )
    .on_select(|format| Message::Disk(DiskMessage::EraseFormat(format)))
    .font(text_font(model))
    .text_size(13)
    .padding(5)
    .width(Length::Fill);

    let scheme = pick_list(
        Some(sheet.scheme),
        sheet.schemes.clone(),
        |scheme: &EraseScheme| scheme.to_string(),
    )
    .on_select(|scheme| Message::Disk(DiskMessage::EraseScheme(scheme)))
    .font(text_font(model))
    .text_size(13)
    .padding(5)
    .width(Length::Fill);

    // The name as the format can keep it
    let kept = sheet.volume_name();
    let name_note = if kept != sheet.name.trim() {
        format!(
            "It will be named \u{201c}{kept}\u{201d}: {} names are up to {} {}.",
            sheet.format.label(),
            sheet.format.max_name_length(),
            if sheet.format == EraseFormat::Fat32 {
                "capital letters or digits"
            } else {
                "characters"
            }
        )
    } else {
        String::new()
    };

    let mut form = column![
        labelled(model, "Name:", name.boxed(), &name_note),
        labelled(model, "Format:", format.boxed(), &format_note(sheet)),
        labelled(model, "Scheme:", scheme.boxed(), sheet.scheme.description()),
    ]
    .spacing(10);
    if sheet.scheme.whole_disk() {
        form = form.push(
            row![
                Space::new().width(LABEL_WIDTH + 8.0),
                text("Every volume on this disk will be erased, not just this one.")
                    .font(semibold_text_font(model))
                    .size(11)
                    .style(|theme: &Theme| alert_icon_style(theme, true)),
            ]
            .boxed(),
        );
    }

    let buttons = row![
        Space::new().width(Length::Fill),
        button(text("Cancel").font(text_font(model)).size(13))
            .on_press(Message::Disk(DiskMessage::EraseCancel))
            .style(button::secondary),
        {
            let mut erase_btn =
                button(text("Erase").font(text_font(model)).size(13)).style(button::danger);
            if sheet.can_make_format() {
                erase_btn = erase_btn.on_press(erase());
            }
            erase_btn
        },
    ]
    .spacing(8)
    .align_y(Vertical::Center);

    let header = row![
        drive_icon(&sheet.drive)
            .svg()
            .width(ICON_SIZE)
            .height(ICON_SIZE),
        column![title, explanation].spacing(6).width(Length::Fill),
    ]
    .spacing(16)
    .align_y(Vertical::Top);

    sheet_modal(
        header.boxed(),
        form.boxed(),
        Some(buttons.boxed()),
        ERASE_SHEET_WIDTH,
    )
}

fn format_note(sheet: &EraseSheet) -> String {
    let description = sheet.format.description();
    if sheet.can_make_format() {
        description.to_string()
    } else {
        format!(
            "{description} Install {} to use this format.",
            sheet.format.package()
        )
    }
}

/// Returns a right-aligned label beside its field, with a note under the field.
fn labelled<'a>(
    model: &'a Fyndyr,
    label: &'a str,
    field: Element<'a, Message>,
    note: &str,
) -> Element<'a, Message> {
    let mut field_column = column![field].spacing(4).width(Length::Fill);
    if !note.is_empty() {
        field_column = field_column.push(
            text(note.to_string())
                .font(text_font(model))
                .size(11)
                .style(secondary_text_style)
                .boxed(),
        );
    }
    row![
        text(label)
            .font(text_font(model))
            .size(13)
            .width(LABEL_WIDTH)
            .align_x(Horizontal::Right),
        field_column,
    ]
    .spacing(8)
    .align_y(Vertical::Top)
    .boxed()
}
