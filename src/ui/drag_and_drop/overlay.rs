use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::message_handlers::drop::drop_copies;
use crate::services::drag_and_drop::payload::DragPayload;
use crate::services::drag_and_drop::state::DragState;
use crate::ui::fonts::{semibold_text_font, ICON_FONT};
use crate::ui::icons::FILE_ICON;
use crate::ui::shared::layers::no_layer;
use crate::ui::styles::{drag_badge_style, drag_count_badge_style, drag_overlay_style};
use iced::widget::{column, container, row, text};
use iced::{Element, Padding, Theme, Widget};

const DRAG_TEXT_SIZE: f32 = 13.0;

/// Returns a small round badge on the dragged items.
fn badge<'a>(
    label: impl text::IntoFragment<'a>,
    style: fn(&Theme) -> container::Style,
    model: &Fyndyr,
) -> Element<'a, Message> {
    container(text(label).size(11).font(semibold_text_font(model)))
        .padding(Padding::new(0.0).horizontal(5.0))
        .style(style)
        .boxed()
}

pub fn drag_overlay<'a>(model: &'a Fyndyr) -> Element<'a, Message> {
    let Some(DragState::Active {
        payload,
        cursor_position,
        ..
    }) = &model.drag_state
    else {
        return no_layer();
    };

    let content = match payload {
        DragPayload::Entries { items } => {
            let entries = &items.entries;
            if entries.is_empty() {
                row![
                    text(FILE_ICON).font(ICON_FONT).size(DRAG_TEXT_SIZE),
                    text("dragging nothing...").size(DRAG_TEXT_SIZE),
                ]
                .spacing(5)
            } else {
                let mut col = column![].spacing(2);

                let preview_paths = entries.iter().take(3);
                let remaining = entries.len().saturating_sub(3);

                for entry in preview_paths {
                    let file_icon = entry.kind().char_icon();
                    let name = entry.name();
                    col = col.push(
                        row![
                            text(file_icon).font(ICON_FONT).size(DRAG_TEXT_SIZE),
                            text(name).size(DRAG_TEXT_SIZE),
                        ]
                        .spacing(5),
                    );
                }

                if remaining > 0 {
                    col = col.push(
                        row![text(format!("…and {} more", remaining)).size(DRAG_TEXT_SIZE)]
                            .spacing(5),
                    );
                }

                // Count badge, and "+" when the drop copies rather than moves
                let mut content = row![col].spacing(8);
                if entries.len() > 1 {
                    let count = entries.len().to_string();
                    content = content.push(badge(count, drag_count_badge_style, model));
                }
                if drop_copies(items, model) && !model.trash_hover {
                    content = content.push(badge("+", drag_badge_style, model));
                }
                content
            }
        }
        DragPayload::FavoriteSidebarItem { item, .. } => row![
            text(item.icon_unicode).font(ICON_FONT).size(DRAG_TEXT_SIZE),
            text(item.label.clone()).size(DRAG_TEXT_SIZE),
        ]
        .spacing(5),
    };

    container(
        container(content)
            .padding(Padding::new(4.0).horizontal(8.0))
            .style(drag_overlay_style),
    )
    .padding(
        Padding::new(0.0)
            .left(cursor_position.x + 10.0)
            .top(cursor_position.y - 30.0),
    )
    .boxed()
}
