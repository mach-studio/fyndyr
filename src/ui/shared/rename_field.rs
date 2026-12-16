use crate::app::message::Message;
use crate::services::rename_state::RENAME_FIELD_ID;
use crate::ui::styles::rename_field_style;
use iced::widget::{text_input, TextInput};
use iced::{Font, Length, Padding};

/// Padding around the text for the focus ring, keeping the text aligned with nearby names.
pub const RENAME_FIELD_PADDING: Padding = Padding {
    top: 1.0,
    right: 3.0,
    bottom: 1.0,
    left: 3.0,
};

/// Returns a rename field for `text`, drawn at the `size` and `font` of the name it edits.
pub fn rename_field(text: &str, size: f32, font: Font) -> TextInput<'_, Message> {
    text_input("", text)
        .id(RENAME_FIELD_ID)
        .on_input(|text| Message::RenameChanged { text })
        .on_submit(Message::CommitRename)
        .size(size)
        .font(font)
        .padding(RENAME_FIELD_PADDING)
        .width(Length::Fill)
        .style(rename_field_style)
}
