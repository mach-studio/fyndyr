use crate::app::message::Message;
use crate::file_systems::entry::FileSystemEntry;
use crate::ui::fonts::ICON_FONT;
use crate::ui::icons::LINK_BADGE_ICON;
use iced::widget::{container, stack, text};
use iced::{border, Color, Element, Length, Widget};

/// Returns `icon`, with a small arrow in its lower left if `entry` is a symbolic link, as Finder marks aliases.
/// The arrow is drawn in `color` on a patch of `background`.
pub fn with_link_badge<'a>(
    icon: Element<'a, Message>,
    entry: &FileSystemEntry,
    size: f32,
    color: Color,
    background: Color,
) -> Element<'a, Message> {
    if !entry.is_symlink() {
        return icon;
    }
    let badge = container(
        text(LINK_BADGE_ICON)
            .font(ICON_FONT)
            .size(size)
            .line_height(1.0)
            .color(color),
    )
    .padding(1)
    .style(move |_| container::Style {
        background: Some(background.into()),
        border: border::rounded(2),
        ..Default::default()
    });
    stack![
        icon,
        container(badge)
            .align_left(Length::Fill)
            .align_bottom(Length::Fill)
    ]
    .boxed()
}
