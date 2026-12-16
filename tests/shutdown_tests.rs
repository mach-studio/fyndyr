//! Exercises runtime Exit effects without closing a real window or needing a display.
mod common;

use futures::{future, StreamExt};
use fyndyr::app::message::{JobMessage, Message, ShutdownMessage};
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::file_systems::operations::{FsError, FsErrorKind};
use fyndyr::file_systems::tagged_entries::TaggedEntries;
use fyndyr::message_handlers::jobs::start_job;
use fyndyr::message_handlers::mutations::{run_mutation, MutationResult};
use fyndyr::services::file_ops::execute::TransferReport;
use fyndyr::services::operations::file_job::job::FileJob;
use fyndyr::services::persistence::database::schema::Schema;
use fyndyr::services::shutdown::ShutdownPhase;
use fyndyr::ui::jobs::state::{JobContext, JobKind};
use iced::Task;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn model() -> Fyndyr {
    Fyndyr {
        schema: Schema::in_memory().unwrap(),
        ..Default::default()
    }
}

fn emits_exit(task: Task<Message>) -> bool {
    let Some(stream) = iced_runtime::task::into_stream(task) else {
        return false;
    };
    futures::executor::block_on(
        stream.any(|action| future::ready(matches!(action, iced_runtime::Action::Exit))),
    )
}

fn mutation_done(model: &Fyndyr, id: u64, result: Result<MutationResult, FsError>) -> Message {
    Message::MutationFinished {
        id,
        title: "Test mutation failed",
        context: JobContext {
            file_system: model.file_system.id(),
            folder: model.operation_folder().to_path_buf(),
            sidebar: model.selected_sidebar.clone(),
        },
        result,
    }
}

fn finish_job(model: &mut Fyndyr, id: u64, report: TransferReport) -> bool {
    emits_exit(update(
        model,
        Message::Job(JobMessage::Finished { id, report }),
    ))
}

#[test]
fn idle_quit_emits_exit_and_blocks_queued_work() {
    let mut model = model();
    assert!(emits_exit(update(&mut model, Message::ExitProgram)));
    assert_eq!(model.shutdown.phase, ShutdownPhase::Exiting);
    assert!(model.shutdown.start_mutation().is_none());
}

#[test]
fn busy_quit_prompts_and_repeated_close_requests_do_not_bypass_it() {
    let mut model = model();
    let (_, cancel) = model.jobs.start(JobKind::Paste, "copy".into());
    for _ in 0..3 {
        assert!(!emits_exit(update(&mut model, Message::ExitProgram)));
        assert_eq!(model.shutdown.phase, ShutdownPhase::Confirming);
    }
    assert!(!cancel.is_cancelled());
    assert!(!emits_exit(update(
        &mut model,
        Message::Shutdown(ShutdownMessage::KeepOpen),
    )));
    assert_eq!(model.shutdown.phase, ShutdownPhase::Running);
    assert!(!cancel.is_cancelled());
}

#[test]
fn wait_and_quit_waits_for_the_last_job_completion() {
    let mut model = model();
    let (first, _) = model.jobs.start(JobKind::Paste, "first".into());
    let (second, _) = model.jobs.start(JobKind::Delete, "second".into());
    assert!(!emits_exit(update(&mut model, Message::ExitProgram)));
    assert!(!emits_exit(update(
        &mut model,
        Message::Shutdown(ShutdownMessage::Wait)
    )));
    assert!(!finish_job(&mut model, first, TransferReport::default()));
    assert_eq!(model.shutdown.phase, ShutdownPhase::Waiting);
    assert!(!emits_exit(update(&mut model, Message::ExitProgram)));
    assert!(finish_job(&mut model, second, TransferReport::default()));
    assert_eq!(model.shutdown.phase, ShutdownPhase::Exiting);
}

#[test]
fn cancellation_requests_do_not_retire_jobs_or_uncancellable_mutations() {
    let mut model = model();
    let (job, cancel) = model.jobs.start(JobKind::Paste, "copy".into());
    let mutation = model.shutdown.start_mutation().unwrap();
    assert!(!emits_exit(update(&mut model, Message::ExitProgram)));
    assert!(!emits_exit(update(
        &mut model,
        Message::Shutdown(ShutdownMessage::CancelJobs)
    )));
    assert!(cancel.is_cancelled());
    assert_eq!(model.jobs.items().len(), 1);
    assert_eq!(model.shutdown.pending_mutations(), 1);
    assert!(!finish_job(
        &mut model,
        job,
        TransferReport {
            cancelled: true,
            ..Default::default()
        }
    ));
    assert_eq!(model.shutdown.phase, ShutdownPhase::Waiting);
    let done = mutation_done(&model, mutation, Ok(MutationResult::Unchanged));
    assert!(emits_exit(update(&mut model, done)));
}

#[test]
fn a_job_finishing_during_the_prompt_does_not_quit_without_a_choice() {
    let mut model = model();
    let (job, _) = model.jobs.start(JobKind::Paste, "copy".into());
    assert!(!emits_exit(update(&mut model, Message::ExitProgram)));
    assert!(!finish_job(&mut model, job, TransferReport::default()));
    assert_eq!(model.shutdown.phase, ShutdownPhase::Confirming);
    assert!(emits_exit(update(
        &mut model,
        Message::Shutdown(ShutdownMessage::Wait)
    )));
}

#[test]
fn a_failed_job_keeps_the_app_open_to_show_the_error() {
    let mut model = model();
    let (job, _) = model.jobs.start(JobKind::Move, "move".into());
    let _ = update(&mut model, Message::ExitProgram);
    let _ = update(&mut model, Message::Shutdown(ShutdownMessage::Wait));
    assert!(!finish_job(
        &mut model,
        job,
        TransferReport::failed(FsError::new(
            FsErrorKind::SourceRetained,
            Path::new("/source"),
            "Source retained; move incomplete",
        ))
    ));
    assert_eq!(model.shutdown.phase, ShutdownPhase::Running);
    assert!(model
        .toasts
        .items()
        .iter()
        .any(|t| t.body.contains("Source retained")));
}

#[test]
fn duplicate_mutation_completions_do_not_allow_an_early_exit() {
    let mut model = model();
    let first = model.shutdown.start_mutation().unwrap();
    let second = model.shutdown.start_mutation().unwrap();
    let _ = update(&mut model, Message::ExitProgram);
    let _ = update(&mut model, Message::Shutdown(ShutdownMessage::Wait));
    for _ in 0..2 {
        let done = mutation_done(&model, first, Ok(MutationResult::Unchanged));
        assert!(!emits_exit(update(&mut model, done)));
        assert_eq!(model.shutdown.pending_mutations(), 1);
    }
    let done = mutation_done(&model, second, Ok(MutationResult::Unchanged));
    assert!(emits_exit(update(&mut model, done)));
}

#[test]
fn a_failed_mutation_cancels_the_exit_request() {
    let mut model = model();
    let id = model.shutdown.start_mutation().unwrap();
    let _ = update(&mut model, Message::ExitProgram);
    let _ = update(&mut model, Message::Shutdown(ShutdownMessage::Wait));
    let done = mutation_done(
        &model,
        id,
        Err(FsError::unsupported(Path::new("/source"), "rename")),
    );
    assert!(!emits_exit(update(&mut model, done)));
    assert_eq!(model.shutdown.phase, ShutdownPhase::Running);
    assert_eq!(model.shutdown.pending_mutations(), 0);
    assert!(!model.toasts.items().is_empty());
}

#[test]
fn new_jobs_and_mutations_are_refused_while_quitting() {
    let mut model = model();
    let (existing, _) = model.jobs.start(JobKind::Paste, "existing".into());
    let _ = update(&mut model, Message::ExitProgram);
    let _ = update(&mut model, Message::Shutdown(ShutdownMessage::Wait));
    let ran = Arc::new(AtomicBool::new(false));
    let worker_ran = ran.clone();
    let task = run_mutation("test", &mut model, move || {
        worker_ran.store(true, Ordering::Relaxed);
        Ok(MutationResult::Unchanged)
    });
    common::finish_task(&mut model, task);
    assert!(!ran.load(Ordering::Relaxed));
    assert_eq!(model.shutdown.pending_mutations(), 0);
    let fs = model.file_system.clone();
    let items = TaggedEntries::new(fs.clone(), std::iter::empty());
    let task = start_job(
        JobKind::Delete,
        &items,
        FileJob::Delete { fs, paths: vec![] },
        None,
        &mut model,
    );
    common::finish_task(&mut model, task);
    assert_eq!(model.jobs.items().len(), 1);
    assert_eq!(model.jobs.items()[0].id, existing);
    assert!(!emits_exit(update(&mut model, Message::NewFile)));
    assert_eq!(model.shutdown.pending_mutations(), 0);
}

#[test]
fn keep_open_does_not_undo_job_cancellation() {
    let mut model = model();
    let (_, cancel) = model.jobs.start(JobKind::Paste, "copy".into());
    let _ = update(&mut model, Message::ExitProgram);
    let _ = update(&mut model, Message::Shutdown(ShutdownMessage::CancelJobs));
    let _ = update(&mut model, Message::Shutdown(ShutdownMessage::KeepOpen));
    assert_eq!(model.shutdown.phase, ShutdownPhase::Running);
    assert!(cancel.is_cancelled());
    assert!(model.shutdown.start_mutation().is_some());
}

#[test]
fn scheduled_worker_is_counted_before_polling_and_panic_still_retires_it() {
    let mut model = model();
    let task = run_mutation("Worker failed", &mut model, || {
        panic!("injected worker panic")
    });
    assert_eq!(model.shutdown.pending_mutations(), 1);
    let _ = update(&mut model, Message::ExitProgram);
    let _ = update(&mut model, Message::Shutdown(ShutdownMessage::Wait));
    assert_eq!(model.shutdown.phase, ShutdownPhase::Waiting);
    common::finish_task(&mut model, task);
    assert_eq!(model.shutdown.pending_mutations(), 0);
    assert_eq!(model.shutdown.phase, ShutdownPhase::Running);
    assert!(model
        .toasts
        .items()
        .iter()
        .any(|t| t.body.contains("unexpectedly")));
}

#[test]
fn read_only_completions_still_clear_loading_state_during_the_prompt() {
    let mut model = model();
    model.shutdown.start_mutation().unwrap();
    let generation = model.folder_load.advance();
    model.is_loading_folder = true;
    let path = model.active_entry.path.clone();
    let _ = update(&mut model, Message::ExitProgram);
    let _ = update(
        &mut model,
        Message::FolderListed {
            generation,
            path,
            result: Ok(vec![]),
        },
    );
    assert!(!model.is_loading_folder);
    assert_eq!(model.shutdown.phase, ShutdownPhase::Confirming);
    let _ = update(&mut model, Message::Shutdown(ShutdownMessage::KeepOpen));
    assert!(!model.is_loading_folder);
}

#[test]
fn a_completed_mutation_updates_the_ui_even_if_quitting_is_abandoned() {
    let mut model = model();
    model.trash_is_empty = true;
    let id = model.shutdown.start_mutation().unwrap();
    let _ = update(&mut model, Message::ExitProgram);
    let done = mutation_done(&model, id, Ok(MutationResult::Trashed));
    assert!(!emits_exit(update(&mut model, done)));
    assert!(!model.trash_is_empty);
    assert_eq!(model.shutdown.phase, ShutdownPhase::Confirming);
    let _ = update(&mut model, Message::Shutdown(ShutdownMessage::KeepOpen));
    assert_eq!(model.shutdown.phase, ShutdownPhase::Running);
    assert!(!model.trash_is_empty);
}
