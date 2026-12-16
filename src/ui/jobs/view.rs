use crate::app::message::{JobMessage, Message};
use crate::app::model::Fyndyr;
use crate::ui::fonts::{semibold_text_font, text_font};
use crate::ui::jobs::state::{progress_text, RunningJob};
use crate::ui::styles::{job_progress_style, popup_style, secondary_text_style};
use crate::ui::toast::view::{close_button, NOTICE_WIDTH};
use iced::alignment::Vertical;
use iced::widget::{column, container, progress_bar, row, text};
use iced::{Element, Length, Widget};

pub fn job_view<'a>(job: &'a RunningJob, model: &'a Fyndyr) -> Element<'a, Message> {
    let status = if job.is_cancelling() {
        "Cancelling\u{2026}".to_string()
    } else {
        progress_text(&job.progress)
    };

    let heading = row![
        text(&job.title)
            .font(semibold_text_font(model))
            .size(13)
            .width(Length::Fill),
        close_button(Message::Job(JobMessage::Cancel { id: job.id })),
    ]
    .spacing(10)
    .align_y(Vertical::Center);

    container(
        column![
            heading,
            progress_bar(0.0..=1.0, job.progress.fraction())
                .girth(6)
                .style(job_progress_style),
            text(status)
                .font(text_font(model))
                .size(11)
                .style(secondary_text_style),
        ]
        .spacing(6),
    )
    .padding(12)
    .width(NOTICE_WIDTH)
    .style(popup_style)
    .boxed()
}
