use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::hosts::disk_actions::DiskAction;
use crate::hosts::known_hosts::append_known_host;
use crate::hosts::ssh_connect::{ConnectOptions, UnverifiedHostKey};
use crate::message_handlers::authentication::{connect_host, login_to_host};
use crate::message_handlers::disk::{run_disk_action, run_erase_request};
use crate::message_handlers::jobs::start_job;
use crate::message_handlers::trash::erase_trash;
use crate::ui::confirm_dialog::state::{ConfirmAction, ConfirmDialog};
use crate::ui::jobs::state::JobKind;
use crate::ui::toast::state::ToastKind;
use iced::Task;

pub fn dismiss_toast(id: u64, model: &mut Fyndyr) -> Task<Message> {
    model.toasts.dismiss(id);
    Task::none()
}

pub fn confirm_dialog_accepted(model: &mut Fyndyr) -> Task<Message> {
    let Some(dialog) = model.confirm_dialog.take() else {
        return Task::none();
    };
    match dialog.accept() {
        ConfirmAction::DeletePermanently(items) => {
            let job = items.delete();
            start_job(JobKind::Delete, &items, job, None, model)
        }
        ConfirmAction::TrustHostKey(host) => trust_host_key(host, model),
        ConfirmAction::EmptyTrash => erase_trash(model),
        ConfirmAction::FirstAid(drive) => run_disk_action(DiskAction::FirstAid, drive, model),
        ConfirmAction::Erase(request) => run_erase_request(request, model),
    }
}

pub fn confirm_dialog_cancelled(model: &mut Fyndyr) -> Task<Message> {
    if let Some(ConfirmDialog {
        action: ConfirmAction::TrustHostKey(host),
        ..
    }) = model.confirm_dialog.take()
    {
        model.key_login_after_trust = None;
        if let Some(login) = &mut model.login_dialog_state {
            login.error_message = Some(format!(
                "Not connected: the host key of {} wasn\u{2019}t trusted.",
                host.name
            ));
            login.keys_rejected = false;
        }
    }
    Task::none()
}

/// Saves the key to ~/.ssh/known_hosts, then reconnects the same way (with keys, or with what was typed).
fn trust_host_key(host: UnverifiedHostKey, model: &mut Fyndyr) -> Task<Message> {
    let saved = ConnectOptions::for_user().known_hosts;
    let key_login = model.key_login_after_trust.take();
    match append_known_host(&saved, &host.name, &host.key) {
        Ok(()) => {
            tracing::info!(
                "trusted the {} key {} of {} in {}",
                host.key.type_label(),
                host.key.fingerprint(),
                host.name,
                saved.display()
            );
            match key_login {
                Some(host) => login_to_host(host, model),
                None => connect_host(model),
            }
        }
        Err(e) => {
            tracing::error!("Couldn't save the host key to {}: {e}", saved.display());
            model.toasts.push(
                ToastKind::Error,
                "Couldn't trust the host",
                format!(
                    "Its key couldn\u{2019}t be saved to {}: {e}",
                    saved.display()
                ),
            );
            Task::none()
        }
    }
}
