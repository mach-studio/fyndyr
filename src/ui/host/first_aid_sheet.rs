use crate::app::message::{DiskMessage, Message};
use crate::app::model::Fyndyr;
use crate::hosts::disk_actions::{device_path, first_aid_verdict, CommandOutcome, FirstAidVerdict};
use crate::hosts::drive::Drive;
use crate::ui::fonts::{semibold_text_font, text_font};
use crate::ui::icons::drive_icon;
use crate::ui::shared::modal::{sheet_modal, FIRST_AID_SHEET_WIDTH};
use crate::ui::styles::{accent_button_style, list_background_style, secondary_text_style};
use iced::alignment::Vertical;
use iced::widget::{button, column, container, row, text, Space};
use iced::{Element, Length, Widget};

const ICON_SIZE: f32 = 64.0;

/// Note for a check started while the volume was mounted, which can see writes as errors.
pub const MOUNTED_CHECK_NOTE: &str = "Checked while mounted. Files written during the check \
     can look like problems that are not there.";

/// What a finished read-only check means. Never a repair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstAidKind {
    Clean,
    Problems,
    NotChecked,
}

/// Words and fsck output for a finished check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FirstAidReport {
    pub kind: FirstAidKind,
    pub headline: String,
    pub summary: String,
    /// Shown when the check ran on a mounted volume.
    pub mounted_note: Option<String>,
    /// Combined stdout and stderr, for the scrollable log.
    pub output: String,
}

/// The sheet while First Aid is checking the volume, then its result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FirstAidSheet {
    pub drive: Drive,
    pub generation: u64,
    /// Mount state when the check started; later mount changes don't rewrite it.
    pub mounted: bool,
    pub phase: FirstAidPhase,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FirstAidPhase {
    Running,
    Finished(FirstAidReport),
}

impl FirstAidSheet {
    pub fn running(drive: Drive, generation: u64) -> Self {
        let mounted = !drive.unmounted;
        Self {
            drive,
            generation,
            mounted,
            phase: FirstAidPhase::Running,
        }
    }

    /// The check never started: shows the reason and Done.
    pub fn failed(drive: Drive, generation: u64, reason: String) -> Self {
        let mut sheet = Self::running(drive, generation);
        sheet.finish(Err(reason));
        sheet
    }

    pub fn is_running(&self) -> bool {
        matches!(self.phase, FirstAidPhase::Running)
    }

    pub fn finish(&mut self, result: Result<CommandOutcome, String>) {
        let report = first_aid_report(self.mounted, &result);
        self.phase = FirstAidPhase::Finished(report);
    }
}

/// Returns the headline, summary and fsck log. A read-only check is never described as a repair.
pub fn first_aid_report(mounted: bool, result: &Result<CommandOutcome, String>) -> FirstAidReport {
    match result {
        Err(reason) => FirstAidReport {
            kind: FirstAidKind::NotChecked,
            headline: "The volume was not checked".to_string(),
            summary: reason.clone(),
            mounted_note: None,
            output: String::new(),
        },
        Ok(outcome) => match first_aid_verdict(outcome) {
            FirstAidVerdict::Clean => FirstAidReport {
                kind: FirstAidKind::Clean,
                headline: "No problems found".to_string(),
                summary: "The volume appears to be OK. Nothing was changed.".to_string(),
                mounted_note: mounted.then(|| MOUNTED_CHECK_NOTE.to_string()),
                output: outcome.output.clone(),
            },
            FirstAidVerdict::ProblemsFound(_) => FirstAidReport {
                kind: FirstAidKind::Problems,
                headline: "Problems were reported".to_string(),
                summary: "Nothing was changed. This was a read-only check (fsck -n), not a repair."
                    .to_string(),
                mounted_note: mounted.then(|| MOUNTED_CHECK_NOTE.to_string()),
                output: outcome.output.clone(),
            },
            FirstAidVerdict::NotChecked(reason) => FirstAidReport {
                kind: FirstAidKind::NotChecked,
                headline: "The volume was not checked".to_string(),
                summary: reason,
                mounted_note: None,
                output: outcome.output.clone(),
            },
        },
    }
}

/// Returns the name, device, file system and mount point.
pub fn volume_identity(drive: &Drive) -> [(&'static str, String); 4] {
    let filesystem = if drive.file_system.is_empty() {
        "Unknown".to_string()
    } else {
        drive.file_system.clone()
    };
    let mount = if drive.unmounted || drive.mount_point.is_empty() {
        "Not mounted".to_string()
    } else {
        drive.mount_point.clone()
    };
    [
        ("Name", drive.volume_label()),
        (
            "Device",
            device_path(drive).unwrap_or_else(|| "Unknown".to_string()),
        ),
        ("File system", filesystem),
        ("Mount point", mount),
    ]
}

pub fn first_aid_sheet_overlay<'a>(
    sheet: &'a FirstAidSheet,
    model: &'a Fyndyr,
) -> Element<'a, Message> {
    let title = text("First Aid").font(semibold_text_font(model)).size(14);
    let mut identity = column![].spacing(2);
    for (label, value) in volume_identity(&sheet.drive) {
        identity = identity.push(
            row![
                text(label)
                    .font(text_font(model))
                    .size(12)
                    .style(secondary_text_style)
                    .width(Length::Fixed(96.0)),
                text(value)
                    .font(text_font(model))
                    .size(12)
                    .width(Length::Fill),
            ]
            .spacing(8)
            .boxed(),
        );
    }

    let (headline, summary, note, output) = match &sheet.phase {
        FirstAidPhase::Running => (
            "Checking\u{2026}".to_string(),
            "Reading the volume with fsck -n. Nothing is being changed.".to_string(),
            sheet.mounted.then(|| MOUNTED_CHECK_NOTE.to_string()),
            "Waiting for fsck.".to_string(),
        ),
        FirstAidPhase::Finished(report) => (
            report.headline.clone(),
            report.summary.clone(),
            report.mounted_note.clone(),
            if report.output.is_empty() {
                "No output.".to_string()
            } else {
                report.output.clone()
            },
        ),
    };

    let mut body = column![
        row![
            drive_icon(&sheet.drive)
                .svg()
                .width(ICON_SIZE)
                .height(ICON_SIZE),
            column![title, identity].spacing(8).width(Length::Fill),
        ]
        .spacing(16)
        .align_y(Vertical::Top),
        text(headline).font(semibold_text_font(model)).size(13),
        text(summary)
            .font(text_font(model))
            .size(12)
            .style(secondary_text_style),
    ]
    .spacing(10);

    if let Some(note) = note {
        body = body.push(
            text(note)
                .font(text_font(model))
                .size(12)
                .style(secondary_text_style)
                .boxed(),
        );
    }

    let log = container(
        text(output)
            .font(text_font(model))
            .size(12)
            .wrapping(text::Wrapping::Word),
    )
    .padding(8)
    .width(Length::Fill)
    .style(list_background_style);

    let footer = if sheet.is_running() {
        None
    } else {
        Some(
            row![
                Space::new().width(Length::Fill),
                button(text("Done").font(text_font(model)).size(13))
                    .on_press(Message::Disk(DiskMessage::FirstAidDismiss))
                    .style(accent_button_style),
            ]
            .align_y(Vertical::Center)
            .boxed(),
        )
    };

    // Only the fsck log scrolls, so Done stays in view on short windows
    sheet_modal(body.boxed(), log.boxed(), footer, FIRST_AID_SHEET_WIDTH)
}
