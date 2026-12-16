use crate::app::message::{InfoMessage, Message, SearchMessage, ShutdownMessage};
use crate::app::model::Fyndyr;
use crate::services::persistence::layout::remember_layout_now;
use crate::services::shutdown::ShutdownPhase;
use iced::Task;

fn busy(model: &Fyndyr) -> bool {
    !model.jobs.is_empty() || model.shutdown.pending_mutations() != 0
}

pub fn request_quit(model: &mut Fyndyr) -> Task<Message> {
    if model.shutdown.is_active() {
        return Task::none();
    }
    if !busy(model) {
        // Blocks queued user actions until the runtime processes Exit
        model.shutdown.phase = ShutdownPhase::Exiting;
        remember_layout_now(model);
        return iced::exit();
    }
    model.shutdown.phase = ShutdownPhase::Confirming;
    model.drag_state = None;
    model.autoscroll = None;
    model.context_menu_state = None;
    Task::none()
}

pub fn update_shutdown(choice: ShutdownMessage, model: &mut Fyndyr) -> Task<Message> {
    if !matches!(
        model.shutdown.phase,
        ShutdownPhase::Confirming | ShutdownPhase::Waiting
    ) {
        return Task::none();
    }
    match choice {
        ShutdownMessage::KeepOpen => model.shutdown.keep_open(),
        ShutdownMessage::Wait | ShutdownMessage::CancelJobs => {
            model.shutdown.phase = ShutdownPhase::Waiting;
            model.search.close();
            if matches!(choice, ShutdownMessage::CancelJobs) {
                for job in model.jobs.items() {
                    job.cancel.cancel();
                }
            }
        }
    }
    finish_if_ready(model)
}

pub fn finish_if_ready(model: &mut Fyndyr) -> Task<Message> {
    if model.shutdown.phase == ShutdownPhase::Waiting && !busy(model) {
        model.shutdown.phase = ShutdownPhase::Exiting;
        remember_layout_now(model);
        iced::exit()
    } else {
        Task::none()
    }
}

/// While the shutdown modal is visible, only operation completions, progress and shutdown controls may run.
/// Read-only answers still update the UI, so Keep Open doesn't leave loading indicators or views stale.
pub fn allowed_while_quitting(message: &Message) -> bool {
    matches!(
        message,
        Message::MutationFinished { .. }
            | Message::Job(_)
            | Message::Shutdown(_)
            | Message::ExitProgram
            | Message::DismissToast { .. }
            | Message::WindowResized { .. }
            | Message::FolderListed { .. }
            | Message::ColumnListed { .. }
            | Message::AvailableSpaceLoaded { .. }
            | Message::HostDrivesLoaded { .. }
            | Message::ConnectionResult { .. }
            | Message::NetworkDeviceFound { .. }
            | Message::NetworkDiscoveryComplete { .. }
            | Message::CacheLoaded { .. }
            | Message::CacheLoadFailed { .. }
            | Message::Info(
                InfoMessage::Progress { .. }
                    | InfoMessage::Finished { .. }
                    | InfoMessage::TrashDetails { .. }
            )
            | Message::Search(SearchMessage::Batch { .. } | SearchMessage::Done { .. })
    )
}
