//! The window as one stack: the content first, then a fixed run of layers above it
//! (context menu, info window, sheets, notices, dialogs, ...).
//!
//! iced keys widget state (scroll offsets, carets) by tree position. Wrapping the content in a new
//! container or stack when a layer opens would move it down the tree, rebuilding the views and resetting
//! their scroll to the top. So the content is always the first child of the same stack, and every layer
//! keeps its own slot, filled with an empty widget when not showing.
use crate::app::message::Message;
use iced::widget::{stack, Space};
use iced::{Element, Widget};

/// Returns the slot of a layer that isn't showing.
pub fn no_layer<'a>() -> Element<'a, Message> {
    Space::new().boxed()
}

/// Returns `content` with `layers` above it, bottom to top. Pass every layer every time,
/// using [`no_layer`] for hidden ones, so each keeps its slot.
pub fn layered<'a>(
    content: Element<'a, Message>,
    layers: impl IntoIterator<Item = Element<'a, Message>>,
) -> Element<'a, Message> {
    stack(std::iter::once(content).chain(layers)).boxed()
}
