use crate::app::message::{DiskMessage, Message};
use crate::app::model::Fyndyr;
use crate::hosts::disk_actions::{
    describe_failure, device_path, plan_commands, proc_mounts, reconcile_drive, run_commands,
    CommandOutcome, DiskAction, DiskActions, Tools,
};
use crate::hosts::drive::{same_device, Drive};
use crate::hosts::erase::{
    describe_erase_failure, erase_command, formatted_device, mount_point_of, mount_with_udisks,
    parent_disk, plan_erase, run_erase, udisks_mount_point, EraseRequest, EraseTools,
};
use crate::hosts::erase_identity::{read_erase_identity, verify_erase_identity};
use crate::message_handlers::host::replace_listed_drive;
use crate::message_handlers::info::get_info;
use crate::services::background::on_thread;
use crate::ui::confirm_dialog::state::ConfirmDialog;
use crate::ui::host::erase_sheet::{EraseSheet, ERASE_NAME_ID};
use crate::ui::host::first_aid_sheet::FirstAidSheet;
use crate::ui::host::info::DriveInfo;
use crate::ui::info::overlay::InfoOverlay;
use crate::ui::sidebar::selection::SidebarSelection;
use crate::ui::toast::state::ToastKind;
use iced::widget::operation;
use iced::Task;

/// Handles the host toolbar's Disk Utility actions on the selected volume.
pub fn update_disk(message: DiskMessage, model: &mut Fyndyr) -> Task<Message> {
    match message {
        DiskMessage::FirstAid { drive } => ask_first_aid(drive, model),
        DiskMessage::FirstAidFinished { generation, result } => {
            first_aid_finished(generation, result, model)
        }
        DiskMessage::FirstAidDismiss => dismiss_first_aid(model),
        DiskMessage::Run { action, drive } => run_disk_action(action, drive, model),
        DiskMessage::Finished {
            action,
            drive,
            notice,
            result,
        } => disk_action_finished(action, drive, notice, result, model),
        DiskMessage::Info { drive } => drive_info(drive, model),
        DiskMessage::Erase { drive } => open_erase_sheet(drive, model),
        DiskMessage::EraseName(name) => {
            if let Some(sheet) = &mut model.erase_sheet {
                sheet.name = name;
            }
            Task::none()
        }
        DiskMessage::EraseFormat(format) => {
            if let Some(sheet) = &mut model.erase_sheet {
                if sheet.formats.contains(&format) {
                    sheet.format = format;
                }
            }
            Task::none()
        }
        DiskMessage::EraseScheme(scheme) => {
            if let Some(sheet) = &mut model.erase_sheet {
                if sheet.schemes.contains(&scheme) {
                    sheet.scheme = scheme;
                }
            }
            Task::none()
        }
        DiskMessage::EraseCancel => {
            model.erase_sheet = None;
            Task::none()
        }
        DiskMessage::EraseSubmit => ask_erase(model),
        DiskMessage::EraseFinished {
            request,
            notice,
            result,
        } => erase_finished(request, notice, result, model),
    }
}

/// Returns what the toolbar offers for the selected volume.
pub fn selected_disk_actions(model: &Fyndyr) -> DiskActions {
    match model.active_host() {
        Some(host) => disk_actions_for(&host.active_drive, model),
        None => DiskActions::default(),
    }
}

fn disk_actions_for(drive: &Drive, model: &Fyndyr) -> DiskActions {
    let Some(host) = model.active_host() else {
        return DiskActions::default();
    };
    DiskActions::for_drive(
        drive,
        host.drives.contains(drive),
        host.is_local(),
        model.disk_action.is_some(),
    )
}

/// Returns whether `action` may run on `drive` now (the toolbar may be out of date).
/// Uses `for_drive`, so Mount, Unmount and First Aid are refused on macOS even from a stale click.
fn allowed(action: DiskAction, drive: &Drive, model: &Fyndyr) -> bool {
    let actions = disk_actions_for(drive, model);
    match action {
        DiskAction::FirstAid => actions.first_aid,
        DiskAction::Erase => actions.erase,
        DiskAction::Mount => actions.mount,
        DiskAction::Unmount => actions.unmount,
        DiskAction::Eject => actions.eject,
    }
}

fn ask_first_aid(drive: Drive, model: &mut Fyndyr) -> Task<Message> {
    if allowed(DiskAction::FirstAid, &drive, model) {
        model.confirm_dialog = Some(ConfirmDialog::first_aid(drive));
    }
    Task::none()
}

/// Starts `action` on a background thread, with a notice while it runs.
pub fn run_disk_action(action: DiskAction, drive: Drive, model: &mut Fyndyr) -> Task<Message> {
    // Erase only runs from its sheet and confirmation (run_erase_request)
    if action == DiskAction::Erase || !allowed(action, &drive, model) {
        tracing::debug!("{} doesn't apply to {:?} now", action.label(), drive);
        return Task::none();
    }
    // Uses the kernel's mount, since the toolbar may still show the pre-Erase mount
    let original = drive;
    let drive = reconcile_drive(&original, &proc_mounts());
    if drive != original {
        replace_listed_drive(model, &original, &drive, true);
    }
    if !allowed(action, &drive, model) {
        tracing::debug!(
            "{} doesn't apply to {:?} after checking mounts",
            action.label(),
            drive
        );
        let label = drive.volume_label();
        if action == DiskAction::Mount && !drive.unmounted {
            model.toasts.push(
                ToastKind::Info,
                format!("\u{201c}{label}\u{201d} is mounted"),
                drive.mount_point.clone(),
            );
        } else if action == DiskAction::Unmount && drive.unmounted {
            model.toasts.push(
                ToastKind::Info,
                format!("\u{201c}{label}\u{201d} isn\u{2019}t mounted"),
                "",
            );
        }
        return refresh_local_host(model);
    }
    if action == DiskAction::FirstAid {
        return start_first_aid(drive, model);
    }
    let label = drive.volume_label();
    let commands = match plan_commands(action, &drive, Tools::detect()) {
        Ok(commands) => commands,
        Err(reason) => {
            model
                .toasts
                .push(ToastKind::Error, failed_title(action, &label), reason);
            return Task::none();
        }
    };

    model.disk_action = Some(action);
    let notice = model.toasts.push(
        ToastKind::Info,
        format!("{} \u{201c}{label}\u{201d}\u{2026}", action.progress()),
        "",
    );
    // udisks may report "already mounted" for a folder the kernel dropped; Mount clears that and retries once
    let retry_mount = action == DiskAction::Mount
        && commands
            .first()
            .and_then(|command| command.first())
            .is_some_and(|program| program == "udisksctl");
    let device = device_path(&drive).unwrap_or_default();
    Task::perform(
        on_thread(move || {
            if retry_mount {
                mount_with_udisks(&device)
            } else {
                run_commands(action, &commands)
            }
        }),
        move |result| {
            Message::Disk(DiskMessage::Finished {
                action,
                drive,
                notice,
                result: result.unwrap_or_else(|| Err("It stopped unexpectedly.".to_string())),
            })
        },
    )
}

fn failed_title(action: DiskAction, label: &str) -> String {
    match action {
        DiskAction::FirstAid => format!("First Aid couldn\u{2019}t check \u{201c}{label}\u{201d}"),
        _ => format!(
            "Couldn\u{2019}t {} \u{201c}{label}\u{201d}",
            action.label().to_lowercase()
        ),
    }
}

fn disk_action_finished(
    action: DiskAction,
    drive: Drive,
    notice: u64,
    result: Result<CommandOutcome, String>,
    model: &mut Fyndyr,
) -> Task<Message> {
    // First Aid reports on its own sheet; ignore its Finished so it can't toast or clear a newer check
    if action == DiskAction::FirstAid {
        return Task::none();
    }
    model.toasts.dismiss(notice);
    model.disk_action = None;
    let label = drive.volume_label();

    let outcome = match result {
        Ok(outcome) => outcome,
        Err(reason) => {
            tracing::error!("{} of {label} failed: {reason}", action.label());
            model
                .toasts
                .push(ToastKind::Error, failed_title(action, &label), reason);
            return Task::none();
        }
    };

    // "Already mounted at …" counts as success only if that folder is really a mount; a stale answer stays an error
    if action == DiskAction::Mount {
        if let Some(path) = adopted_mount(&drive, &outcome) {
            let live = Drive {
                mount_point: path.clone(),
                unmounted: false,
                ..drive.clone()
            };
            replace_listed_drive(model, &drive, &live, true);
            remember_mount_state(action, &live, &mut model.unmounted_drives);
            if !outcome.succeeded() {
                model.toasts.push(
                    ToastKind::Info,
                    format!("\u{201c}{label}\u{201d} is mounted"),
                    path,
                );
            }
            return refresh_local_host(model);
        }
    }
    if !outcome.succeeded() {
        tracing::error!("{} of {label} failed: {:?}", action.label(), outcome);
        model.toasts.push(
            ToastKind::Error,
            failed_title(action, &label),
            describe_failure(action, &label, &outcome),
        );
        return Task::none();
    }

    remember_mount_state(action, &drive, &mut model.unmounted_drives);
    refresh_local_host(model)
}

/// Returns the folder a mount landed in, if udisks or the mount table names one.
fn adopted_mount(drive: &Drive, outcome: &CommandOutcome) -> Option<String> {
    let mounts = proc_mounts();
    let from_table = device_path(drive).and_then(|device| mount_point_of(&device, &mounts));
    let from_udisks = udisks_mount_point(&outcome.output);
    if let Some(path) = from_table {
        return Some(path);
    }
    if mounts.is_empty() && outcome.succeeded() {
        return from_udisks;
    }
    from_udisks.filter(|path| {
        outcome.succeeded()
            || crate::hosts::erase::parse_mounts(&mounts)
                .iter()
                .any(|mount| &mount.mount_point == path)
    })
}

/// Keeps an unmounted volume on the host view so Mount can bring it back; forgets it once remounted or ejected.
pub fn remember_mount_state(action: DiskAction, drive: &Drive, unmounted: &mut Vec<Drive>) {
    unmounted.retain(|known| known.name != drive.name);
    if action == DiskAction::Unmount {
        unmounted.push(Drive {
            unmounted: true,
            ..drive.clone()
        });
    }
}

/// Shows fsck's result on the sheet that started the check. Results from earlier checks, or arriving after
/// the sheet finished, are ignored.
fn first_aid_finished(
    generation: u64,
    result: Result<CommandOutcome, String>,
    model: &mut Fyndyr,
) -> Task<Message> {
    let current = model
        .first_aid_sheet
        .as_ref()
        .is_some_and(|sheet| sheet.generation == generation && sheet.is_running());
    if !current {
        return Task::none();
    }
    if let Some(sheet) = &mut model.first_aid_sheet {
        sheet.finish(result);
    }
    if model.disk_action == Some(DiskAction::FirstAid) {
        model.disk_action = None;
    }
    Task::none()
}

/// Handles Done on a finished sheet. A running check stays up, since dismissing it would look like cancellation.
fn dismiss_first_aid(model: &mut Fyndyr) -> Task<Message> {
    let running = model
        .first_aid_sheet
        .as_ref()
        .is_some_and(|sheet| sheet.is_running());
    if !running {
        model.first_aid_sheet = None;
    }
    Task::none()
}

fn start_first_aid(drive: Drive, model: &mut Fyndyr) -> Task<Message> {
    let generation = model
        .first_aid_sheet
        .as_ref()
        .map(|sheet| sheet.generation.wrapping_add(1))
        .unwrap_or(1);
    let commands = match plan_commands(DiskAction::FirstAid, &drive, Tools::detect()) {
        Ok(commands) => commands,
        Err(reason) => {
            model.disk_action = None;
            model.first_aid_sheet = Some(FirstAidSheet::failed(drive, generation, reason));
            return Task::none();
        }
    };
    model.disk_action = Some(DiskAction::FirstAid);
    model.first_aid_sheet = Some(FirstAidSheet::running(drive, generation));
    Task::perform(
        on_thread(move || run_commands(DiskAction::FirstAid, &commands)),
        move |result| {
            Message::Disk(DiskMessage::FirstAidFinished {
                generation,
                result: result.unwrap_or_else(|| Err("It stopped unexpectedly.".to_string())),
            })
        },
    )
}

/// Opens the Erase sheet (name, format, scheme). Nothing is erased yet.
fn open_erase_sheet(drive: Drive, model: &mut Fyndyr) -> Task<Message> {
    if !allowed(DiskAction::Erase, &drive, model) {
        tracing::debug!("Erase doesn't apply to {:?} now", drive);
        return Task::none();
    }
    let tools = EraseTools::detect();
    if tools.available_formats().is_empty() {
        model.toasts.push(
            ToastKind::Error,
            format!(
                "Can\u{2019}t erase \u{201c}{}\u{201d}",
                drive.volume_label()
            ),
            "No formatting tools are installed. Install dosfstools (FAT32, for old TVs \
             and cameras), exfatprogs (exFAT), e2fsprogs (ext4), or ntfs-3g (NTFS).",
        );
        return Task::none();
    }
    model.erase_sheet = Some(EraseSheet::new(drive, &tools));
    operation::focus(ERASE_NAME_ID).chain(operation::text_input::select_all(ERASE_NAME_ID))
}

/// Handles the sheet's Erase button: closes the sheet and asks once more.
fn ask_erase(model: &mut Fyndyr) -> Task<Message> {
    let Some(sheet) = model.erase_sheet.take() else {
        return Task::none();
    };
    if !sheet.can_make_format() {
        model.toasts.push(
            ToastKind::Error,
            format!("Can\u{2019}t erase as {}", sheet.format.label()),
            format!(
                "Install {} to make {} volumes.",
                sheet.format.package(),
                sheet.format.label()
            ),
        );
        model.erase_sheet = Some(sheet);
        return Task::none();
    }
    if !allowed(DiskAction::Erase, &sheet.drive, model) {
        return Task::none();
    }
    // Records the drive's identity now; the root script re-checks it after the password
    let identity = device_path(&sheet.drive)
        .ok_or_else(|| {
            format!(
                "Fyndyr doesn\u{2019}t know the device of \u{201c}{}\u{201d}.",
                sheet.drive.volume_label()
            )
        })
        .and_then(|device| read_erase_identity(&model.device_roots, &device));
    match identity {
        Ok(identity) => {
            model.confirm_dialog = Some(ConfirmDialog::erase(sheet.request(identity)));
        }
        Err(reason) => {
            tracing::warn!("not erasing {:?}: {reason}", sheet.drive);
            model.toasts.push(
                ToastKind::Error,
                erase_failed_title(&sheet.drive.volume_label()),
                reason,
            );
        }
    }
    Task::none()
}

/// Erases after confirmation: checks the drive again, then runs the steps as root in the background with a notice.
pub fn run_erase_request(request: EraseRequest, model: &mut Fyndyr) -> Task<Message> {
    if !allowed(DiskAction::Erase, &request.drive, model) {
        tracing::warn!("Erase doesn't apply to {:?} now", request.drive);
        return Task::none();
    }
    let label = request.drive.volume_label();
    // Last check before the password prompt that it is still the confirmed drive
    if let Err(change) = verify_erase_identity(&request.identity, &model.device_roots) {
        tracing::warn!("not erasing {label}: {change}");
        model.toasts.push(
            ToastKind::Error,
            erase_failed_title(&label),
            "The drive changed after you chose Erase. Nothing was erased.",
        );
        return Task::none();
    }
    let tools = Tools::detect();
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    let planned = plan_erase(&request, &EraseTools::detect(), &mounts)
        .and_then(|plan| erase_command(&plan, tools).map(|command| (plan, command)));
    let (plan, command) = match planned {
        Ok(planned) => planned,
        Err(reason) => {
            model
                .toasts
                .push(ToastKind::Error, erase_failed_title(&label), reason);
            return Task::none();
        }
    };
    tracing::info!("erasing {label}: {:?}", plan.steps);

    model.disk_action = Some(DiskAction::Erase);
    let notice = model.toasts.push(
        ToastKind::Info,
        format!("Erasing \u{201c}{label}\u{201d}\u{2026}"),
        format!(
            "Making \u{201c}{}\u{201d} ({}). Don\u{2019}t remove the disk.",
            plan.name,
            request.format.label()
        ),
    );
    Task::perform(
        on_thread(move || run_erase(&command, &plan.target, tools)),
        move |result| {
            Message::Disk(DiskMessage::EraseFinished {
                request,
                notice,
                result: result.unwrap_or_else(|| Err("It stopped unexpectedly.".to_string())),
            })
        },
    )
}

fn erase_failed_title(label: &str) -> String {
    format!("Couldn\u{2019}t erase \u{201c}{label}\u{201d}")
}

fn erase_finished(
    request: EraseRequest,
    notice: u64,
    result: Result<CommandOutcome, String>,
    model: &mut Fyndyr,
) -> Task<Message> {
    model.toasts.dismiss(notice);
    model.disk_action = None;
    let label = request.drive.volume_label();
    let updated = match &result {
        Ok(outcome) if outcome.succeeded() => Some(erased_volume(&request, &outcome.output)),
        _ => None,
    };
    match result {
        Ok(outcome) if outcome.succeeded() => {
            let where_mounted = updated.as_ref().and_then(|drive| {
                (!drive.unmounted && !drive.mount_point.is_empty())
                    .then(|| drive.mount_point.clone())
            });
            let detail = match where_mounted {
                Some(path) => format!(
                    "It is now \u{201c}{}\u{201d}, formatted as {}, and mounted at {path}.",
                    request.volume_name(),
                    request.format.label()
                ),
                None => format!(
                    "It is now \u{201c}{}\u{201d}, formatted as {}. Mount it to copy files onto it.",
                    request.volume_name(),
                    request.format.label()
                ),
            };
            model.toasts.push(
                ToastKind::Info,
                format!("Erased \u{201c}{label}\u{201d}"),
                detail,
            );
        }
        Ok(outcome) => {
            tracing::error!("Erase of {label} failed: {:?}", outcome);
            model.toasts.push(
                ToastKind::Error,
                erase_failed_title(&label),
                describe_erase_failure(&label, &outcome),
            );
        }
        Err(reason) => {
            tracing::error!("Erase of {label} failed: {reason}");
            model
                .toasts
                .push(ToastKind::Error, erase_failed_title(&label), reason);
        }
    }
    // The old row describes the pre-format stick; selects the volume just made instead
    if let Some(updated) = updated {
        forget_erased_volume(model, &request, &updated);
        replace_listed_drive(model, &request.drive, &updated, true);
    } else {
        model
            .unmounted_drives
            .retain(|known| !same_volume_name(known, &request.drive));
    }
    refresh_local_host(model)
}

/// Returns the volume Erase just made: the new device, name, and mount folder.
fn erased_volume(request: &EraseRequest, output: &str) -> Drive {
    let mut drive = request.drive.clone();
    if let Some(device) = formatted_device(&drive, request.scheme) {
        drive.name = device;
    }
    drive.label = request.volume_name();
    drive.file_system = request.format.file_system_name().to_string();
    drive.is_removable = true;
    if let Some(path) = udisks_mount_point(output) {
        drive.mount_point = path;
        drive.unmounted = false;
        // Prefers the mount table, so a path udisks only remembers isn't offered
        let live = reconcile_drive(&drive, &proc_mounts());
        if !live.unmounted || proc_mounts().is_empty() {
            return if live.unmounted { drive } else { live };
        }
    }
    reconcile_drive(&drive, &proc_mounts())
}

fn forget_erased_volume(model: &mut Fyndyr, request: &EraseRequest, updated: &Drive) {
    let disk = device_path(updated).and_then(|device| parent_disk(&device));
    model.unmounted_drives.retain(|known| {
        if same_volume_name(known, &request.drive) || same_volume_name(known, updated) {
            return false;
        }
        if request.scheme.whole_disk() {
            if let Some(disk) = &disk {
                if device_path(known)
                    .and_then(|device| parent_disk(&device))
                    .as_deref()
                    == Some(disk.as_str())
                {
                    return false;
                }
            }
        }
        true
    });
    // Keeps an unmounted volume listed if the next refresh misses it, so Mount can bring it back
    if updated.unmounted {
        model.unmounted_drives.push(updated.clone());
    }
}

fn same_volume_name(known: &Drive, drive: &Drive) -> bool {
    same_device(known, drive) || known.name == drive.name
}

/// Reloads the local host's volumes if they're shown; otherwise they reload when the host is chosen again.
fn refresh_local_host(model: &Fyndyr) -> Task<Message> {
    match model.active_host() {
        Some(host) if host.is_local() && model.selected_sidebar == SidebarSelection::Host => {
            Task::done(Message::RefreshHost { host: host.clone() })
        }
        _ => Task::none(),
    }
}

/// Shows the volume's details in a Get Info panel.
fn drive_info(drive: Drive, model: &mut Fyndyr) -> Task<Message> {
    let Some(host) = model.active_host() else {
        return Task::none();
    };
    if !host.drives.contains(&drive) {
        return Task::none();
    }
    let info = DriveInfo {
        host: if host.name.is_empty() {
            host.ip.clone()
        } else {
            host.name.clone()
        },
        is_local: host.is_local(),
        drive,
    };
    get_info(InfoOverlay::Drive(info), model)
}
