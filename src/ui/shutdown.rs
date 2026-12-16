use crate::app::message::{Message, ShutdownMessage};
use crate::app::model::Fyndyr;
use crate::services::shutdown::ShutdownPhase;
use crate::ui::fonts::{semibold_text_font, text_font};
use crate::ui::shared::layers::no_layer;
use crate::ui::shared::opaque::opaque;
use crate::ui::styles::{accent_button_style, backdrop_style, popup_style};
use iced::alignment::Horizontal;
use iced::widget::{button, center, column, container, text};
use iced::{Element, Length, Theme, Widget};

/// Where a shutdown button sits, matching a stacked alert: default on top, destructive below, Cancel at the bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShutdownButtonRole {
    Primary,
    Destructive,
    Secondary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShutdownButton {
    pub label: &'static str,
    pub message: ShutdownMessage,
    pub role: ShutdownButtonRole,
}

/// Returns the quitting sheet's buttons, top to bottom. Wait and Quit is hidden once quitting is underway.
pub fn shutdown_buttons(phase: ShutdownPhase, has_jobs: bool) -> Vec<ShutdownButton> {
    if !matches!(phase, ShutdownPhase::Confirming | ShutdownPhase::Waiting) {
        return Vec::new();
    }
    let mut buttons = Vec::new();
    if phase == ShutdownPhase::Confirming {
        buttons.push(ShutdownButton {
            label: "Wait and Quit",
            message: ShutdownMessage::Wait,
            role: ShutdownButtonRole::Primary,
        });
    }
    if has_jobs {
        buttons.push(ShutdownButton {
            label: "Cancel Jobs and Quit",
            message: ShutdownMessage::CancelJobs,
            role: ShutdownButtonRole::Destructive,
        });
    }
    buttons.push(ShutdownButton {
        label: "Keep Open",
        message: ShutdownMessage::KeepOpen,
        role: ShutdownButtonRole::Secondary,
    });
    buttons
}

fn shutdown_button_style(role: ShutdownButtonRole) -> fn(&Theme, button::Status) -> button::Style {
    match role {
        ShutdownButtonRole::Primary => accent_button_style,
        ShutdownButtonRole::Destructive => button::danger,
        ShutdownButtonRole::Secondary => button::secondary,
    }
}

pub fn shutdown_overlay<'a>(model: &'a Fyndyr) -> Element<'a, Message> {
    let phase = model.shutdown.phase;
    if phase == ShutdownPhase::Running {
        return no_layer();
    }
    let waiting = phase == ShutdownPhase::Waiting;
    let title = if waiting {
        "Finishing before quitting"
    } else if phase == ShutdownPhase::Exiting {
        "Closing Fyndyr"
    } else {
        "File operations are still running"
    };
    let status = format!(
        "{} file jobs and {} filesystem mutations are pending. \
         Rename, Trash, and Empty Trash must finish. \
         Cancelling jobs waits for them to stop and finish cleanup; \
         a filesystem or network call may take time to return.",
        model.jobs.items().len(),
        model.shutdown.pending_mutations()
    );
    let mut content = column![
        text(title).font(semibold_text_font(model)).size(15).boxed(),
        text(status).font(text_font(model)).size(13).boxed(),
    ]
    .spacing(12)
    .align_x(Horizontal::Center);

    if phase != ShutdownPhase::Exiting {
        for choice in shutdown_buttons(phase, !model.jobs.is_empty()) {
            content = content.push(
                button(text(choice.label).font(text_font(model)).size(13))
                    .on_press(Message::Shutdown(choice.message))
                    .style(shutdown_button_style(choice.role))
                    .boxed(),
            );
        }
        if waiting {
            content = content.push(
                text("Keep Open cancels quitting. Jobs already asked to stop will still stop.")
                    .font(text_font(model))
                    .size(12)
                    .boxed(),
            );
        }
    }
    let panel = container(content).padding(20).width(380).style(popup_style);
    opaque(
        center(panel)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(backdrop_style),
    )
    .boxed()
}
