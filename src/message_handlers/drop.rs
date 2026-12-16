use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::tagged_entries::TaggedEntries;
use crate::message_handlers::jobs::start_job;
use crate::message_handlers::trash::trash_items;
use crate::services::drag_and_drop::payload::DragPayload;
use crate::services::drag_and_drop::rules::{
    autoscroll_step, copy_key_held, drop_action, paths_to_drop, DropAction,
};
use crate::services::drag_and_drop::state::DragState;
use crate::ui::jobs::state::JobKind;
use crate::utils::get_os_trash;
use iced::widget::operation;
use iced::widget::operation::scrollable::AbsoluteOffset;
use iced::widget::operation::Animation;
use iced::Task;
use std::path::{Path, PathBuf};

/// Returns the files and folders being dragged, once a drag is under way.
pub fn dragged_items(model: &Fyndyr) -> Option<&TaggedEntries> {
    match &model.drag_state {
        Some(DragState::Active {
            payload: DragPayload::Entries { items },
            ..
        }) => Some(items),
        _ => None,
    }
}

/// Returns whether dropping the dragged items into `folder` would do anything.
pub fn accepts_drop(folder: &Path, model: &Fyndyr) -> bool {
    let protection = crate::services::trash_protection::TrashProtection::for_current_user();
    if model.is_trash_location() || (model.file_system.is_local() && protection.contains(folder)) {
        return false;
    }
    dragged_items(model).is_some_and(|items| {
        if items.fs.is_local() && items.paths().iter().any(|path| protection.contains(path)) {
            return false;
        }
        let same = items.is_on(model.file_system.as_ref());
        paths_to_drop(&items.paths(), folder, same).is_some()
    })
}

/// Returns whether the Trash would take the drag: local items not already in it.
pub fn trash_accepts_drop(model: &Fyndyr) -> bool {
    dragged_items(model).is_some_and(|items| {
        let protection = crate::services::trash_protection::TrashProtection::for_current_user();
        items.fs.is_local()
            && !items.paths().iter().any(|path| protection.contains(path))
            && paths_to_drop(&items.paths(), &get_os_trash(), true).is_some()
    })
}

/// Returns the folder a drop on `entry` goes into: the folder itself, a file's folder,
/// or `None` for a file among search results.
pub fn entry_drop_folder(entry: &FileSystemEntry, model: &Fyndyr) -> Option<PathBuf> {
    if model.is_trash_location() {
        return None;
    }
    if entry.is_dir() {
        Some(entry.path.clone())
    } else if model.search.is_active() {
        None
    } else {
        entry.path.parent().map(Path::to_path_buf)
    }
}

/// Returns whether the list or grid would take the drop for the shown folder.
pub fn list_is_drop_target(model: &Fyndyr) -> bool {
    if model.search.is_active() {
        return false;
    }
    let folder = &model.active_entry.path;
    let over = match &model.hover_drop_folder {
        Some(hovered) => hovered == folder,
        None => model.list_hover,
    };
    over && accepts_drop(folder, model)
}

/// Handles a release over the list or grid; an item under the pointer has already taken the drop.
pub fn list_released(model: &mut Fyndyr) -> Task<Message> {
    model.autoscroll = None;
    if dragged_items(model).is_none() || model.search.is_active() {
        return Task::none();
    }
    let Some(DragState::Active {
        payload: DragPayload::Entries { items },
        ..
    }) = model.drag_state.take()
    else {
        return Task::none();
    };
    let folder = model.active_entry.path.clone();
    drop_into(items, folder, model)
}

/// Handles a release over a path bar step.
pub fn path_segment_released(path: PathBuf, model: &mut Fyndyr) -> Task<Message> {
    model.path_segment_hover = None;
    match model.drag_state.take() {
        Some(DragState::Active {
            payload: DragPayload::Entries { items },
            ..
        }) => drop_into(items, path, model),
        other => {
            model.drag_state = other;
            Task::none()
        }
    }
}

/// Handles a release over the Trash: items not already in it go there.
pub fn trash_released(model: &mut Fyndyr) -> Task<Message> {
    if !trash_accepts_drop(model) {
        return Task::none();
    }
    let Some(DragState::Active {
        payload: DragPayload::Entries { items },
        ..
    }) = model.drag_state.take()
    else {
        return Task::none();
    };
    let Some(paths) = paths_to_drop(&items.paths(), &get_os_trash(), true) else {
        return Task::none();
    };
    let items = TaggedEntries::new(
        items.fs.clone(),
        items
            .entries
            .iter()
            .filter(|entry| paths.contains(&entry.path))
            .cloned(),
    );
    trash_items(items, model)
}

/// Handles drag movement down the list: scrolls near its edges.
pub fn list_drag_moved(y: f32, model: &mut Fyndyr) -> Task<Message> {
    model.autoscroll_column = None;
    let scroll = match (model.path_type, model.search.is_active()) {
        (crate::ui::path::path_type::PathType::Icon, true) => &model.search.icon_scroll,
        (crate::ui::path::path_type::PathType::Icon, false) => &model.icon_scroll,
        (_, true) => &model.search.scroll,
        (_, false) => &model.list_scroll,
    };
    model.autoscroll = dragged_items(model)
        .and(autoscroll_step(y, scroll.viewport_height))
        .filter(|_| scroll.viewport_height > 0.0);
    Task::none()
}

/// Scrolls one frame while dragging near the list's edge.
pub fn autoscroll(model: &mut Fyndyr) -> Task<Message> {
    let Some(step) = model.autoscroll.filter(|_| dragged_items(model).is_some()) else {
        model.autoscroll = None;
        return Task::none();
    };
    if model.path_type == crate::ui::path::path_type::PathType::Column {
        return crate::message_handlers::columns::autoscroll(step, model);
    }
    let id = match (model.path_type, model.search.is_active()) {
        (crate::ui::path::path_type::PathType::Icon, true) => model.search.icon_results_id.clone(),
        (crate::ui::path::path_type::PathType::Icon, false) => model.icon_id.clone(),
        (_, true) => model.search.results_id.clone(),
        (_, false) => model.list_id.clone(),
    };
    operation::scrollable::scroll_by(id, AbsoluteOffset { x: 0.0, y: step }, Animation::Instant)
}

/// Returns whether dropping `items` here would copy rather than move.
pub fn drop_copies(items: &TaggedEntries, model: &Fyndyr) -> bool {
    let same = items.is_on(model.file_system.as_ref());
    drop_action(same, copy_key_held(model.active_modifiers)) == DropAction::Copy
}

/// Moves or copies `items` into `folder` on the shown file system.
/// A drop into one of the items, or of items already in the folder, does nothing.
pub fn drop_into(items: TaggedEntries, folder: PathBuf, model: &mut Fyndyr) -> Task<Message> {
    if crate::message_handlers::trash::refuse_ordinary_action(model) {
        return Task::none();
    }
    let protection = crate::services::trash_protection::TrashProtection::for_current_user();
    let allowed = protection
        .check_target(model.file_system.as_ref(), &folder)
        .and_then(|()| {
            for path in items.paths() {
                protection.check_entry(items.fs.as_ref(), &path)?;
            }
            Ok(())
        });
    if let Err(error) = allowed {
        model.toasts.error("Trash is protected", &error);
        return Task::none();
    }
    let same = items.is_on(model.file_system.as_ref());
    let Some(paths) = paths_to_drop(&items.paths(), &folder, same) else {
        tracing::debug!("ignoring a drop of {:?} into {:?}", items, folder);
        return Task::none();
    };
    let items = TaggedEntries::new(
        items.fs.clone(),
        items
            .entries
            .iter()
            .filter(|entry| paths.contains(&entry.path))
            .cloned(),
    );

    if drop_copies(&items, model) {
        let job = items.copy_into(model.file_system.clone(), folder.clone());
        start_job(JobKind::Drop, &items, job, Some(&folder), model)
    } else {
        let job = items.move_into(folder.clone());
        start_job(JobKind::Move, &items, job, Some(&folder), model)
    }
}
