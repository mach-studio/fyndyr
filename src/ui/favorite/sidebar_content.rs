use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::services::drag_and_drop::state::DragState;
use crate::ui::context_menu::target::ContextMenuTarget;
use crate::ui::favorite::sidebar_item::FavoriteSidebarItem;
use crate::ui::fonts::{sidebar_font, ICON_FONT};
use crate::ui::hover::event::HoverEvent;
use crate::ui::hover::target::HoverTarget;
use crate::ui::shared::rename_field::rename_field;
use crate::ui::sidebar::selection::SidebarSelection;
use crate::ui::styles::{
    drop_indicator_ring_style, drop_target_rule_style, sidebar_icon_color, sidebar_item_style,
    SidebarItemState,
};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::rule;
use iced::widget::{column, container, mouse_area, row, stack, text, Space};
use iced::{Element, Length, Padding, Theme, Widget};

/// Approximate favorite height, used to tell its top half from its bottom half during a drag.
pub const FAVORITE_ITEM_HEIGHT: f32 = 27.5;

const SIDEBAR_TEXT_SIZE: f32 = 13.0;

/// Space between favorites, where the insertion indicator is centered.
const FAVORITE_GAP: f32 = 6.0;

/// Height of the opened insertion gap. Taller than half a favorite, so the pointer lands in the gap it opened and nothing flickers.
pub const FAVORITE_GAP_OPEN: f32 = 24.0;

/// Drop indicator ring diameter and line thickness.
const DROP_INDICATOR_RING: f32 = 6.0;
const DROP_INDICATOR_LINE: f32 = 2.0;

pub fn favorite_sidebar_content(model: &Fyndyr) -> Element<'_, Message> {
    let mut favorites = column![];

    for (index, item) in model.favorites.iter().enumerate() {
        favorites = favorites.push(favorite_gap(index, model));
        favorites = favorites.push(favorite_item(item.clone(), index, model));
    }
    favorites = favorites.push(favorite_gap(model.favorites.len(), model));

    // Only leaving this area clears the drop target, so gaps opening under the pointer can't clear it
    mouse_area(
        container(favorites)
            .width(Length::Fill)
            .padding(Padding::new(0.0).horizontal(5.0)),
    )
    .on_exit(Message::FavoritesDragExited)
    .boxed()
}

fn favorite_item(item: FavoriteSidebarItem, index: usize, model: &Fyndyr) -> Element<'_, Message> {
    let mut col = column![];

    let renaming = model
        .rename_state
        .as_ref()
        .filter(|rename| rename.target.is_favorite(&item));

    let dragging = matches!(model.drag_state, Some(DragState::Active { .. }));
    let state = item_state(index, model);

    let mut button = mouse_area(
        container(
            row![
                text(item.icon_unicode)
                    .font(ICON_FONT)
                    .color(sidebar_icon_color(
                        &model.settings.theme(),
                        state.selected,
                        model.window_focused,
                    ))
                    .size(20)
                    .width(40)
                    .align_y(Vertical::Center)
                    .align_x(Horizontal::Center),
                if let Some(rename) = renaming {
                    container(rename_field(
                        &rename.text,
                        SIDEBAR_TEXT_SIZE,
                        sidebar_font(model, state.selected),
                    ))
                    .boxed()
                } else {
                    container(
                        text(item.label.clone())
                            .font(sidebar_font(model, state.selected))
                            .size(SIDEBAR_TEXT_SIZE)
                            .align_y(Vertical::Center),
                    )
                    .boxed()
                },
            ]
            .height(Length::Shrink)
            .width(Length::Fill)
            .align_y(Vertical::Center),
        )
        .style({
            let focused = model.window_focused;
            move |theme: &Theme| sidebar_item_style(theme, state, focused)
        }),
    )
    .on_press(Message::FavoritePressed { index })
    .on_release(Message::FavoriteReleased { index })
    .on_enter(Message::Hover {
        target: HoverTarget::Favorite(index),
        event: HoverEvent::Enter,
    })
    .on_exit(Message::Hover {
        target: HoverTarget::Favorite(index),
        event: HoverEvent::Exit,
    })
    .on_right_press(Message::OpenContextMenu {
        target: ContextMenuTarget::Favorite(item),
    })
    .interaction(iced::mouse::Interaction::Pointer);
    if dragging {
        button = button.on_move(move |point| Message::FavoriteDragMoved { index, y: point.y });
    }

    col = col.push(button);

    col.boxed()
}

/// Returns the gap above favorite `index` (or after the last). It opens with the drop indicator when a drag would insert there.
fn favorite_gap(index: usize, model: &Fyndyr) -> Element<'_, Message> {
    let dragging = matches!(model.drag_state, Some(DragState::Active { .. }));
    let open = dragging && open_favorite_gap(model) == Some(index);
    let at_end = index == 0 || index == model.favorites.len();
    let height = match (open, at_end) {
        (true, _) => FAVORITE_GAP_OPEN,
        (false, true) => 0.0,
        (false, false) => FAVORITE_GAP,
    };
    let marker: Element<'_, Message> = if open && model.favorite_drop_index == Some(index) {
        container(drop_indicator())
            .height(Length::Fill)
            .align_y(Vertical::Center)
            .boxed()
    } else {
        Space::new().boxed()
    };
    // Keeps the same widget structure while dragging
    let mut gap = mouse_area(stack![
        Space::new().width(Length::Fill).height(height),
        marker
    ]);
    if dragging {
        gap = gap
            .on_enter(Message::FavoriteGapHovered { index })
            .on_move(move |_| Message::FavoriteGapHovered { index })
            .on_release(Message::FavoriteGapReleased { index });
    }
    gap.boxed()
}

/// Returns a Finder-style insertion indicator: a ring at the leading edge and a thin line.
fn drop_indicator<'a>() -> Element<'a, Message> {
    let ring = container(Space::new())
        .width(DROP_INDICATOR_RING)
        .height(DROP_INDICATOR_RING)
        .style(drop_indicator_ring_style);
    let line = rule::horizontal(DROP_INDICATOR_LINE).style(drop_target_rule_style);
    container(
        row![ring, line]
            .align_y(Vertical::Center)
            .width(Length::Fill),
    )
    .height(DROP_INDICATOR_RING)
    .padding(Padding::new(0.0).left(8.0).right(10.0))
    .boxed()
}

/// Returns the open gap in the favorites, if any.
pub fn open_favorite_gap(model: &Fyndyr) -> Option<usize> {
    model
        .favorite_drop_index
        .or_else(|| model.favorite_drop_into.and(model.favorite_gap))
}

fn item_state(index: usize, model: &Fyndyr) -> SidebarItemState {
    let dragging = matches!(model.drag_state, Some(DragState::Active { .. }));
    SidebarItemState {
        selected: model.selected_sidebar == SidebarSelection::Favorite(index)
            && model.host_ip == "127.0.0.1",
        hovered: Some(index) == model.favorite_hover_index,
        drop_target: dragging && model.favorite_drop_into == Some(index),
    }
}
