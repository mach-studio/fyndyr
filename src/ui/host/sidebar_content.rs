use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::ui::context_menu::target::ContextMenuTarget;
use crate::ui::fonts::{sidebar_font, ICON_FONT};
use crate::ui::host::sidebar_item::HostSidebarItem;
use crate::ui::hover::event::HoverEvent;
use crate::ui::hover::target::HoverTarget;
use crate::ui::sidebar::selection::SidebarSelection;
use crate::ui::styles::{sidebar_icon_color, sidebar_item_style, SidebarItemState};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{container, mouse_area, row, text};
use iced::{Element, Length, Padding, Theme, Widget};

pub fn host_sidebar_content(item: HostSidebarItem, model: &Fyndyr) -> Element<'_, Message> {
    let state = item_state(&item, model);

    let mouse_area = mouse_area(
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
                    .align_x(Horizontal::Center)
                    .align_y(Vertical::Center),
                text(item.label.clone())
                    .font(sidebar_font(model, state.selected))
                    .size(13)
                    .align_y(Vertical::Center),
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
    .on_press(Message::RefreshHost {
        host: model.sidebar_host(&item),
    })
    .on_right_press(Message::OpenContextMenu {
        target: ContextMenuTarget::Host(item.clone()),
    })
    .on_enter(Message::Hover {
        target: HoverTarget::Host(item.ip.clone()),
        event: HoverEvent::Enter,
    })
    .on_exit(Message::Hover {
        target: HoverTarget::Host(item.ip.clone()),
        event: HoverEvent::Exit,
    })
    .interaction(iced::mouse::Interaction::Pointer);

    container(mouse_area)
        .id("host_sidebar_content")
        .width(Length::Fill)
        .padding(Padding::new(0.0).horizontal(10.0))
        .boxed()
}

fn item_state(item: &HostSidebarItem, model: &Fyndyr) -> SidebarItemState {
    let is_local = model.host_ip == "127.0.0.1";
    let is_remote = model.remote_hosts.iter().any(|h| h.ip == item.ip);
    let accent = model.selected_sidebar == SidebarSelection::Host && model.host_ip == item.ip;
    SidebarItemState {
        selected: accent && (is_local || is_remote),
        hovered: model.host_hover_ip.as_ref() == Some(&item.ip),
        drop_target: false,
    }
}
