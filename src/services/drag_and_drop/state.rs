use crate::services::drag_and_drop::payload::DragPayload;
use iced::Point;

#[derive(Clone, Debug)]
pub enum DragState {
    Pending {
        payload: DragPayload,
        start_position: Point,
        /// The press arrives before the pointer moves that led to it, so the first move after it gives the real start.
        anchored: bool,
    },
    Active {
        payload: DragPayload,
        cursor_position: Point,
    },
}
