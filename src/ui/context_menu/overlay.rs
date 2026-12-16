use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::ui::context_menu::item::ContextMenuItem;
use crate::ui::fonts::ICON_FONT;
use crate::ui::shared::layers::no_layer;
use crate::ui::shared::modal::{clamp_submenu_offset, clamp_to_bounds};
use crate::ui::styles::{
    backdrop_style, context_menu_item_disabled_style, context_menu_item_style, overlay_panel_style,
    rule_style,
};
use iced::widget::{
    button, column, container, mouse_area, responsive, row, rule, scrollable, text, Column, Space,
};
use iced::{Element, Length, Padding, Point, Size, Theme, Widget};

/// Width of a menu's items, and of a sub-menu's.
const MENU_WIDTH: f32 = 250.0;
const SUBMENU_WIDTH: f32 = 200.0;
/// Padding around a menu's items.
const MENU_PADDING: f32 = 10.0;
/// Fixed item and separator heights, so a sub-menu can line up with the item that opened it.
pub const MENU_ITEM_HEIGHT: f32 = 24.0;
pub const MENU_SEPARATOR_HEIGHT: f32 = 21.0;

/// Returns a menu panel's height, including padding.
pub fn menu_height(items: &[ContextMenuItem]) -> f32 {
    items
        .iter()
        .map(|item| match item {
            ContextMenuItem::Separator => MENU_SEPARATOR_HEIGHT,
            _ => MENU_ITEM_HEIGHT,
        })
        .sum::<f32>()
        + 2.0 * MENU_PADDING
}

/// Returns a menu panel's size, including padding.
pub fn menu_size(items: &[ContextMenuItem], width: f32) -> Size {
    Size::new(width + 2.0 * MENU_PADDING, menu_height(items))
}

/// Where a context menu (and its submenu, if any) is drawn so the whole group stays inside `bounds`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuPlacement {
    pub origin: Point,
    pub submenu_on_right: bool,
    pub menu_viewport: f32,
    pub submenu_offset: f32,
    pub submenu_viewport: f32,
}

/// Places the menu at `click`, flipping the submenu left if needed, then shifting the group to stay inside `bounds`.
/// A panel taller than the window starts at the top and scrolls (`*_viewport` is the on-screen height).
pub fn place_context_menu(
    click: Point,
    menu: Size,
    submenu: Option<(f32, Size)>,
    bounds: Size,
) -> MenuPlacement {
    let panel = submenu.map(|(_, size)| size.width).unwrap_or(0.0);
    let submenu_on_right = match submenu {
        None => true,
        Some((_, size)) => {
            click.x + menu.width + size.width <= bounds.width || click.x < size.width
        }
    };
    let width = menu.width + panel;
    let height = match submenu {
        None => menu.height,
        Some((offset, size)) => menu.height.max(offset + size.height),
    };
    let x = if submenu_on_right {
        click.x
    } else {
        click.x - panel
    };
    let origin = clamp_to_bounds(
        Point::new(x, click.y),
        Size::new(width, height.min(bounds.height)),
        bounds,
    );
    let (submenu_offset, submenu_viewport) = match submenu {
        None => (0.0, 0.0),
        Some((offset, size)) => {
            let offset = clamp_submenu_offset(offset, size.height, origin.y, bounds.height);
            let viewport = size
                .height
                .min((bounds.height - origin.y - offset).max(0.0));
            (offset, viewport)
        }
    };
    MenuPlacement {
        origin,
        submenu_on_right,
        menu_viewport: menu.height.min((bounds.height - origin.y).max(0.0)),
        submenu_offset,
        submenu_viewport,
    }
}

fn maybe_scroll<'a>(
    panel: Element<'a, Message>,
    content_height: f32,
    viewport: f32,
) -> Element<'a, Message> {
    if content_height > viewport && viewport > 0.0 {
        scrollable(panel)
            .width(Length::Shrink)
            .height(viewport)
            .boxed()
    } else {
        panel
    }
}

pub fn context_menu_overlay<'a>(model: &Fyndyr) -> Element<'a, Message> {
    let Some(menu) = &model.context_menu_state else {
        return no_layer();
    };

    let items = menu.items.clone();
    let pos = menu.position;
    let active = menu.active_submenu;
    let positioned_menu = responsive(move |bounds| {
        let main_size = menu_size(&items, MENU_WIDTH);
        let submenu = active.and_then(|index| {
            let ContextMenuItem::SubMenu { items: child, .. } = items.get(index)? else {
                return None;
            };
            Some((
                submenu_offset(&items, index),
                menu_size(child, SUBMENU_WIDTH),
            ))
        });
        let place = place_context_menu(pos, main_size, submenu, bounds);
        let menu_content = maybe_scroll(
            menu_panel(&items, MENU_WIDTH, active),
            main_size.height,
            place.menu_viewport,
        );
        let submenu_panel = active.and_then(|index| {
            let ContextMenuItem::SubMenu { items: child, .. } = items.get(index)? else {
                return None;
            };
            let child_size = menu_size(child, SUBMENU_WIDTH);
            let panel = maybe_scroll(
                menu_panel(child, SUBMENU_WIDTH, None),
                child_size.height,
                place.submenu_viewport,
            );
            Some(column![Space::new().height(place.submenu_offset), panel])
        });
        let menu_row = match submenu_panel {
            None => row![Space::new().width(place.origin.x), menu_content],
            Some(panel) if place.submenu_on_right => {
                row![Space::new().width(place.origin.x), menu_content, panel]
            }
            Some(panel) => row![Space::new().width(place.origin.x), panel, menu_content],
        };
        column![Space::new().height(place.origin.y), menu_row]
    });

    let backdrop = mouse_area(
        container("")
            .width(Length::Fill)
            .height(Length::Fill)
            .style(backdrop_style),
    )
    .on_press(Message::CloseContextMenu);

    iced::widget::stack![backdrop, positioned_menu].boxed()
}

/// Returns how far below the top of its menu the item at `index` is.
pub fn submenu_offset(items: &[ContextMenuItem], index: usize) -> f32 {
    items
        .iter()
        .take(index)
        .map(|item| match item {
            ContextMenuItem::Separator => MENU_SEPARATOR_HEIGHT,
            _ => MENU_ITEM_HEIGHT,
        })
        .sum()
}

/// Returns a menu's items in a panel. With a sub-menu open, its item stays highlighted; moving onto another item closes it.
fn menu_panel<'a>(
    items: &[ContextMenuItem],
    width: f32,
    active_submenu: Option<usize>,
) -> Element<'a, Message> {
    let mut menu_column = Column::new().width(width);

    for (index, item) in items.iter().enumerate() {
        let entry: Element<'a, Message> = match item {
            ContextMenuItem::Separator => row![rule::horizontal(0.5).style(rule_style)]
                .width(Length::Fill)
                .height(MENU_SEPARATOR_HEIGHT)
                .padding(Padding::new(MENU_PADDING))
                .boxed(),
            ContextMenuItem::Action {
                label,
                action,
                icon_unicode,
                enabled,
            } => {
                let style = if *enabled {
                    context_menu_item_style
                } else {
                    context_menu_item_disabled_style
                };

                let mut btn = button(
                    row![
                        text(icon_unicode.unwrap_or(' ')).font(ICON_FONT).width(20),
                        text(label.clone()).size(14).width(Length::Fill),
                    ]
                    .spacing(5),
                )
                .padding(Padding::new(2.0).horizontal(10))
                .width(Length::Fill)
                .height(MENU_ITEM_HEIGHT)
                .style(style);

                if *enabled {
                    btn = btn.on_press(Message::ContextMenuAction {
                        action: action.clone(),
                    });
                }

                if active_submenu.is_some() {
                    mouse_area(btn)
                        .on_enter(Message::CloseContextSubMenu)
                        .boxed()
                } else {
                    btn.boxed()
                }
            }
            ContextMenuItem::SubMenu {
                label,
                icon_unicode,
                enabled,
                ..
            } => {
                let open = active_submenu == Some(index);
                let enabled = *enabled;
                let mut btn = button(
                    row![
                        text(icon_unicode.unwrap_or(' ')).font(ICON_FONT).width(20),
                        text(label.clone()).size(14).width(Length::Fill),
                        text('›').size(18),
                    ]
                    .spacing(5),
                )
                .padding(Padding::new(2.0).horizontal(10))
                .width(Length::Fill)
                .height(MENU_ITEM_HEIGHT)
                .style(move |theme: &Theme, status| {
                    if !enabled {
                        context_menu_item_disabled_style(theme, status)
                    } else if open {
                        context_menu_item_style(theme, button::Status::Hovered)
                    } else {
                        context_menu_item_style(theme, status)
                    }
                });
                if enabled {
                    btn = btn.on_press(Message::OpenContextSubMenu { index });
                }

                if enabled && !open {
                    mouse_area(btn)
                        .on_enter(Message::OpenContextSubMenu { index })
                        .boxed()
                } else {
                    btn.boxed()
                }
            }
        };
        menu_column = menu_column.push(entry);
    }

    container(menu_column)
        .width(Length::Shrink)
        .padding(MENU_PADDING)
        .style(overlay_panel_style)
        .boxed()
}
