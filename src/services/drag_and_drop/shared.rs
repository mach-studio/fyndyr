use crate::app::model::Fyndyr;
use crate::services::drag_and_drop::payload::DragPayload;
use crate::services::drag_and_drop::state::DragState;
use crate::services::error::ServiceError;
use iced::Point;

const DRAG_THRESHOLD: f32 = 6.0;

pub fn drag_pressed(payload: DragPayload, model: &mut Fyndyr) -> Result<DragState, ServiceError> {
    if matches!(&payload, DragPayload::Entries { .. }) && model.is_trash_location() {
        return Err(ServiceError::Other(
            "Dragging Trash entries is disabled".to_string(),
        ));
    }
    tracing::trace!("drag pressed for payload: {:?}", payload);

    Ok(DragState::Pending {
        payload,
        start_position: model.cursor_position,
        anchored: false,
    })
}

pub fn drag_moved(position: Point, model: &mut Fyndyr) {
    if model.mouse_button_down {
        if let Some(drag) = &mut model.drag_state {
            match drag {
                DragState::Pending {
                    anchored: anchored @ false,
                    start_position,
                    ..
                } => {
                    *start_position = position;
                    *anchored = true;
                }
                DragState::Pending {
                    payload,
                    start_position,
                    ..
                } => {
                    // Moved far enough to count as a drag
                    let dx = position.x - start_position.x;
                    let dy = position.y - start_position.y;
                    let distance_squared = dx * dx + dy * dy;

                    if distance_squared > DRAG_THRESHOLD * DRAG_THRESHOLD {
                        tracing::debug!(
                            "dragged distance: {:?}  threshold: {:?}  payload: {:?}",
                            distance_squared,
                            DRAG_THRESHOLD * DRAG_THRESHOLD,
                            payload,
                        );
                        let payload = payload.clone();
                        let new_state = DragState::Active {
                            payload,
                            cursor_position: position,
                        };
                        model.drag_state = Some(new_state);

                        model.narrow_selection_to = None;
                    }
                }
                DragState::Active {
                    cursor_position, ..
                } => {
                    *cursor_position = position;
                }
            }
        }
    }
}

/// Cancels the drag: nothing is dropped and no click happens on release.
pub fn cancel_drag(model: &mut Fyndyr) {
    model.drag_state = None;
    model.favorite_drop_index = None;
    model.narrow_selection_to = None;
    model.favorite_drop_into = None;
    model.favorite_gap = None;
    model.autoscroll = None;
    model.autoscroll_column = None;
}
