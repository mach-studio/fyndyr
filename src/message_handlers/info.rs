use crate::app::message::{InfoMessage, Message};
use crate::app::model::Fyndyr;
use crate::file_systems::operations::FsResult;
use crate::hosts::host_info::UNKNOWN;
use crate::message_handlers::cache::load_info_preview;
use crate::services::operations::folder_stats::operation::FolderStatsOperation;
use crate::services::operations::folder_stats::results::FolderStatsResults;
use crate::services::operations::operation::Operation;
use crate::ui::info::overlay::InfoOverlay;
use crate::ui::info::section::InfoSection;
use crate::ui::path::info::PathInfo;
use crate::ui::path::path_type::PathType;
use crate::ui::selection::primary_selected;
use crate::ui::sidebar::selection::SidebarSelection;
use crate::ui::trash::sidebar_item::TrashSidebarItem;
use iced::Task;

/// Shows Get Info for the keyboard selection, with the same rules as the context menus:
/// column view offers it for folders only, and an empty selection reports on the shown folder.
pub fn selection_info(model: &Fyndyr) -> Option<InfoOverlay> {
    if !matches!(
        model.selected_sidebar,
        SidebarSelection::Favorite(_) | SidebarSelection::Trash
    ) {
        return None;
    }
    let entry = if model.selected_entries.is_empty() {
        model.active_entry.clone()
    } else {
        let primary = primary_selected(model)?.clone();

        if model.path_type == PathType::Column && !model.search.is_active() && !primary.is_dir() {
            return None;
        }
        primary
    };
    Some(InfoOverlay::Path(PathInfo {
        entry,
        stats: Default::default(),
        trash_details: None,
    }))
}

pub fn update_info(message: InfoMessage, model: &mut Fyndyr) -> Task<Message> {
    match message {
        InfoMessage::TrashDetails {
            generation,
            path,
            result,
        } => {
            if model.info_load.is_current(generation) && model.file_system.is_local() {
                if let Some(InfoOverlay::Path(info)) = &mut model.info_overlay {
                    if info.entry.path == path {
                        info.trash_details = Some(result);
                    }
                }
            }
            Task::none()
        }
        InfoMessage::Open { overlay } => get_info(overlay, model),
        InfoMessage::ToggleSection { section } => toggle_info_section(section, model),
        InfoMessage::Progress {
            generation,
            results,
        } => info_progress(generation, results, model),
        InfoMessage::Finished { generation, result } => info_loaded(generation, result, model),
        InfoMessage::Close => close_info_overlay(model),
        InfoMessage::HostLoaded {
            generation,
            remote,
            values,
        } => {
            if model.info_load.is_current(generation) {
                if let Some(InfoOverlay::Host(info)) = &mut model.info_overlay {
                    if info.remote.as_deref() == Some(remote.as_str()) {
                        let get = |key| values.get(key).cloned().unwrap_or_else(|| UNKNOWN.into());
                        info.architecture = get("architecture");
                        info.cores = get("cores");
                        info.total_memory = get("total_memory");
                        info.os = get("os");
                        info.kernel = get("kernel");
                        info.used_memory = get("used_memory");
                        info.boot_time = get("boot_time");
                        info.uptime = get("uptime");
                    }
                }
            }
            Task::none()
        }
    }
}

pub fn get_info(mut overlay: InfoOverlay, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("getting info for: {:?}", overlay);

    if let InfoOverlay::Trash(info) = &mut overlay {
        info.entry = TrashSidebarItem::from_path(info.entry.path.clone()).entry;
    }

    model.clear_info_overlays();
    let generation = model.info_load.advance();
    model.info_sections.expand_supported(&overlay);
    model.info_overlay = Some(overlay.clone());

    let trash_details = match &overlay {
        InfoOverlay::Path(info)
            if cfg!(target_os = "linux")
                && model.file_system.is_local()
                && crate::services::trash_restore::HomeTrash::for_current_user()
                    .is_item(&info.entry.path) =>
        {
            let path = info.entry.path.clone();
            Task::perform(
                async move {
                    let worker_path = path.clone();
                    let result = crate::services::background::on_thread(move || {
                        crate::services::trash_restore::HomeTrash::for_current_user()
                            .details(&worker_path)
                    })
                    .await
                    .unwrap_or_else(|| {
                        Err(crate::file_systems::operations::FsError::unsupported(
                            &path,
                            "Reading Trash metadata",
                        ))
                    });
                    (path, result)
                },
                move |(path, result)| {
                    Message::Info(InfoMessage::TrashDetails {
                        generation,
                        path,
                        result,
                    })
                },
            )
        }
        _ => Task::none(),
    };
    let preview = match &overlay {
        InfoOverlay::Path(info) => load_info_preview(&info.entry, model),
        _ => Task::none(),
    };
    let host_details = match &overlay {
        InfoOverlay::Host(info) => match &info.remote {
            Some(remote) => load_remote_host_info(remote.clone(), generation, model),
            None => Task::none(),
        },
        _ => Task::none(),
    };

    let stats_path = overlay.stats_path();

    model.info_overlay = Some(overlay);

    if let Some(path) = stats_path {
        let operation = FolderStatsOperation {
            fs: model.file_system.clone(),
            path,
        };

        let stats = Task::sip(
            operation.into_sipper(),
            move |results| {
                Message::Info(InfoMessage::Progress {
                    generation,
                    results,
                })
            },
            move |result| Message::Info(InfoMessage::Finished { generation, result }),
        );
        return Task::batch([preview, stats, trash_details]);
    }

    Task::batch([preview, trash_details, host_details])
}

/// Reads a remote host's details on a worker thread, so the popup opens without waiting for the host.
fn load_remote_host_info(remote: String, generation: u64, model: &Fyndyr) -> Task<Message> {
    let Some(connection) = model.host_connections.get(&remote).cloned() else {
        return Task::none();
    };
    Task::perform(
        async move {
            crate::services::background::on_thread(move || {
                crate::hosts::host_info::remote_host_info(&connection)
            })
            .await
            .unwrap_or_default()
        },
        move |values| {
            Message::Info(InfoMessage::HostLoaded {
                generation,
                remote,
                values,
            })
        },
    )
}

pub fn toggle_info_section(section: InfoSection, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!("toggling info for: {:?}", section);

    if model.info_sections.is_expanded(section) {
        model.info_sections.collapse(section);
    } else {
        model.info_sections.expand(section);
    }
    Task::none()
}

pub fn info_progress(
    generation: u64,
    stats: FolderStatsResults,
    model: &mut Fyndyr,
) -> Task<Message> {
    if !model.info_load.is_current(generation) {
        return Task::none();
    }
    match &mut model.info_overlay {
        Some(InfoOverlay::Favorite(info)) => info.stats = stats,
        Some(InfoOverlay::Trash(info)) => info.stats = stats,
        Some(InfoOverlay::Path(info)) => info.stats = stats,
        _ => {}
    }

    Task::none()
}

pub fn info_loaded(
    generation: u64,
    result: FsResult<FolderStatsResults>,
    model: &mut Fyndyr,
) -> Task<Message> {
    if !model.info_load.is_current(generation) {
        tracing::debug!("ignoring stats for info that is no longer shown");
        return Task::none();
    }
    match &mut model.info_overlay {
        Some(InfoOverlay::Favorite(info)) => match result {
            Ok(stats) => {
                info.stats = stats;
            }
            Err(e) => {
                tracing::error!(
                    "Caught an error loading info for {:?}: {:#?}",
                    info.entry.path,
                    e
                );
            }
        },

        Some(InfoOverlay::Trash(info)) => match result {
            Ok(stats) => {
                info.stats = stats;
            }
            Err(e) => {
                tracing::error!(
                    "Caught an error loading info for {:?}: {:#?}",
                    info.entry.path,
                    e
                );
            }
        },

        Some(InfoOverlay::Path(info)) => match result {
            Ok(stats) => {
                info.stats = stats;
            }
            Err(e) => {
                tracing::error!(
                    "Caught an error loading info for {:?}: {:#?}",
                    info.entry.path,
                    e
                );
            }
        },

        _ => {}
    }

    Task::none()
}

pub fn close_info_overlay(model: &mut Fyndyr) -> Task<Message> {
    model.clear_info_overlays();
    Task::none()
}
