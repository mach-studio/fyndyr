use crate::app::message::Message;
use crate::app::model::Fyndyr;
use iced::Task;

/// Handles a drag over the sidebar, inserting at `index` (0 is before the first favorite).
pub fn drag_into_drop_zone(index: usize, model: &mut Fyndyr) -> Task<Message> {
    tracing::trace!(
        "favorite drag enter: index={:?}, selected={:?}, drag_state={:?}, drop_index={:?}",
        index,
        model.selected_entries,
        model.drag_state,
        model.favorite_drop_index,
    );

    model.favorite_drop_index = Some(index);
    model.favorite_gap = Some(index);

    Task::none()
}
