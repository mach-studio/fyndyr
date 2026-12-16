use futures::StreamExt;
use fyndyr::app::message::{DiskMessage, Message};
use fyndyr::app::model::Fyndyr;
use fyndyr::hosts::disk_actions::{CommandOutcome, DiskAction};
use fyndyr::hosts::drive::Drive;
use fyndyr::message_handlers::disk::update_disk;
use fyndyr::ui::confirm_dialog::state::ConfirmDialog;
use fyndyr::ui::events::handle_event;
use fyndyr::ui::host::first_aid_sheet::{
    first_aid_report, volume_identity, FirstAidKind, FirstAidPhase, FirstAidSheet,
    MOUNTED_CHECK_NOTE,
};
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::Event;

fn usb(unmounted: bool) -> Drive {
    Drive {
        name: "sdb1".into(),
        mount_point: if unmounted {
            String::new()
        } else {
            "/run/media/kenny/USB".into()
        },
        file_system: "vfat".into(),
        label: "USB".into(),
        unmounted,
        is_removable: true,
        ..Default::default()
    }
}

fn outcome(code: Option<i32>, output: &str) -> CommandOutcome {
    CommandOutcome {
        code,
        output: output.to_string(),
    }
}

fn running(generation: u64, unmounted: bool) -> FirstAidSheet {
    FirstAidSheet::running(usb(unmounted), generation)
}

fn model_with(sheet: FirstAidSheet, action: Option<DiskAction>) -> Fyndyr {
    Fyndyr {
        first_aid_sheet: Some(sheet),
        disk_action: action,
        ..Default::default()
    }
}

fn apply(model: &mut Fyndyr, generation: u64, result: Result<CommandOutcome, String>) {
    let _ = update_disk(DiskMessage::FirstAidFinished { generation, result }, model);
}

fn messages(model: &mut Fyndyr, key: Key, modifiers: Modifiers) -> Vec<Message> {
    let task = handle_event(
        model,
        Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: iced::keyboard::key::Physical::Unidentified(
                iced::keyboard::key::NativeCode::Unidentified,
            ),
            location: iced::keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }),
    );
    let mut out = Vec::new();
    if let Some(mut stream) = iced_runtime::task::into_stream(task) {
        futures::executor::block_on(async {
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(message) = action {
                    out.push(message);
                }
            }
        });
    }
    out
}

fn report_of(model: &Fyndyr) -> &fyndyr::ui::host::first_aid_sheet::FirstAidReport {
    match &model.first_aid_sheet.as_ref().unwrap().phase {
        FirstAidPhase::Finished(report) => report,
        FirstAidPhase::Running => panic!("the check is still marked running"),
    }
}

#[test]
fn a_clean_check_says_nothing_was_changed_and_keeps_the_log() {
    let output = "/dev/sdb1: 12/3456 files, 34/5678 blocks";
    let mut model = model_with(running(1, true), Some(DiskAction::FirstAid));
    apply(&mut model, 1, Ok(outcome(Some(0), output)));
    let report = report_of(&model);
    assert_eq!(report.kind, FirstAidKind::Clean);
    assert_eq!(report.headline, "No problems found");
    assert!(report.summary.contains("Nothing was changed"));
    assert!(!report.summary.to_lowercase().contains("repair"));
    assert!(report.mounted_note.is_none());
    assert_eq!(report.output, output);
    assert!(model.disk_action.is_none());
    assert!(model.toasts.items().is_empty());
}

#[test]
fn problems_and_a_mounted_volume_are_not_called_a_repair() {
    let output = "Free blocks count wrong\n/dev/sdb1: ********** WARNING";
    let mut model = model_with(running(3, false), None);
    apply(&mut model, 3, Ok(outcome(Some(4), output)));
    let report = report_of(&model);
    assert_eq!(report.kind, FirstAidKind::Problems);
    assert_eq!(report.headline, "Problems were reported");
    assert!(report.summary.contains("fsck -n"));
    assert!(report.summary.contains("not a repair"));
    assert!(!report.headline.to_lowercase().contains("repaired"));
    assert!(!report.summary.to_lowercase().contains("repaired"));
    assert_eq!(report.mounted_note.as_deref(), Some(MOUNTED_CHECK_NOTE));
    assert_eq!(report.output, output);
}

#[test]
fn a_process_error_and_an_unsupported_tool_are_not_a_clean_check() {
    let spawn = first_aid_report(
        false,
        &Err("Couldn\u{2019}t run /usr/sbin/fsck: No such file".into()),
    );
    assert_eq!(spawn.kind, FirstAidKind::NotChecked);
    assert!(spawn.summary.contains("No such file"));
    assert!(spawn.output.is_empty());
    assert!(spawn.mounted_note.is_none());

    let refused = first_aid_report(
        true,
        &Ok(outcome(Some(8), "You need to be a super user to run fsck.")),
    );
    assert_eq!(refused.kind, FirstAidKind::NotChecked);
    assert!(refused.summary.contains("administrator password"));
    assert!(refused.mounted_note.is_none());
    assert!(refused.output.contains("super user"));

    let mut model = model_with(running(1, false), None);
    apply(
        &mut model,
        1,
        Err("Couldn\u{2019}t run /usr/sbin/fsck: No such file".into()),
    );
    assert_eq!(report_of(&model).kind, FirstAidKind::NotChecked);
    assert!(model.toasts.items().is_empty());
}

#[test]
fn the_sheet_names_the_volume_that_was_checked() {
    let rows = volume_identity(&usb(false));
    assert_eq!(rows[0], ("Name", "USB".to_string()));
    assert_eq!(rows[1].0, "Device");
    assert!(rows[1].1.contains("sdb1"));
    assert_eq!(rows[2], ("File system", "vfat".to_string()));
    assert_eq!(rows[3], ("Mount point", "/run/media/kenny/USB".to_string()));
    assert_eq!(volume_identity(&usb(true))[3].1, "Not mounted");
}

#[test]
fn a_late_result_does_not_replace_another_check() {
    let mut model = model_with(running(2, false), Some(DiskAction::FirstAid));
    apply(&mut model, 1, Ok(outcome(Some(0), "old")));
    assert!(model.first_aid_sheet.as_ref().unwrap().is_running());
    assert_eq!(model.disk_action, Some(DiskAction::FirstAid));

    apply(&mut model, 2, Ok(outcome(Some(0), "current")));
    assert_eq!(report_of(&model).output, "current");

    apply(&mut model, 2, Ok(outcome(Some(4), "too late")));
    assert_eq!(report_of(&model).output, "current");
    assert_eq!(report_of(&model).kind, FirstAidKind::Clean);
}

#[test]
fn done_escape_and_return_dismiss_only_a_finished_sheet() {
    let mut model = model_with(running(1, false), None);
    assert!(messages(&mut model, Key::Named(Named::Escape), Modifiers::empty()).is_empty());
    assert!(messages(&mut model, Key::Named(Named::Enter), Modifiers::empty()).is_empty());
    let _ = update_disk(DiskMessage::FirstAidDismiss, &mut model);
    assert!(model.first_aid_sheet.as_ref().unwrap().is_running());

    apply(&mut model, 1, Ok(outcome(Some(0), "ok")));
    assert!(matches!(
        messages(&mut model, Key::Named(Named::Enter), Modifiers::empty()).as_slice(),
        [Message::Disk(DiskMessage::FirstAidDismiss)]
    ));
    assert!(matches!(
        messages(
            &mut model,
            Key::Named(Named::Escape),
            Modifiers::COMMAND | Modifiers::empty()
        )
        .as_slice(),
        [Message::Disk(DiskMessage::FirstAidDismiss)]
    ));
    // Return must not trigger a disk action
    let dot = messages(&mut model, Key::Character(".".into()), Modifiers::COMMAND);
    assert!(matches!(
        dot.as_slice(),
        [Message::Disk(DiskMessage::FirstAidDismiss)]
    ));
    let _ = update_disk(DiskMessage::FirstAidDismiss, &mut model);
    assert!(model.first_aid_sheet.is_none());
}

#[test]
fn a_confirmation_still_owns_return_and_the_results_do_not_start_another_check() {
    let mut model = model_with(running(1, false), None);
    apply(&mut model, 1, Ok(outcome(Some(0), "ok")));
    model.confirm_dialog = Some(ConfirmDialog::first_aid(usb(false)));
    assert!(matches!(
        messages(&mut model, Key::Named(Named::Enter), Modifiers::empty()).as_slice(),
        [Message::ConfirmDialogAccepted]
    ));
    assert!(model.first_aid_sheet.is_some());
}
