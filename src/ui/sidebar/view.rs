use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::ui::favorite::sidebar_content::favorite_sidebar_content;
use crate::ui::fonts::{semibold_text_font, ICON_FONT};
use crate::ui::host::sidebar_content::host_sidebar_content;
use crate::ui::host::sidebar_item::HostSidebarItem;
use crate::ui::icons::{FONT_ICON, REMOTE_HOST_ICON, THEME_ICON};
use crate::ui::network::sidebar_content::network_sidebar_content;
use crate::ui::shared::window_buttons::window_close_button;
use crate::ui::styles::section_text_style;
use crate::ui::surfaces::Surfaces;
use crate::ui::trash::sidebar_content::trash_sidebar_content;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, mouse_area, row, scrollable, text, Space};
use iced::{Element, Length, Padding, Widget};

const RESIZE_HANDLE_WIDTH: f32 = 6.0;

/// Returns the sidebar: the favorites and locations (scrolling if needed), and the font/theme footer.
/// Under Hyprland, which draws no window frame, it starts with a close button.
pub fn sidebar_view(model: &Fyndyr) -> Element<'_, Message> {
    let mut items = column![].width(Length::Fill).spacing(4.0);

    items = items.push(section_header_text("Favorites", model));
    items = items.push(favorite_sidebar_content(model));
    items = items.push(section_header_text("Locations", model));
    items = items.push(host_sidebar_content(model.local_host_item.clone(), model));
    items = items.push(network_sidebar_content(model));
    items = items.push(trash_sidebar_content(model));

    if !model.remote_hosts.is_empty() {
        items = items.push(section_header_text("Remote Hosts", model));
        for host in &model.remote_hosts {
            items = items.push(host_sidebar_content(
                HostSidebarItem {
                    id: host.id,
                    label: host.label.clone(),
                    icon_unicode: REMOTE_HOST_ICON,
                    ip: host.ip.clone(),
                },
                model,
            ));
        }
    }

    // Keeps the first section clear of the title bar; under Hyprland, the close button takes its place
    let top = window_close_button(model).unwrap_or_else(|| Space::new().height(8.0).boxed());
    let content = column![
        top,
        scrollable(items)
            .width(Length::Fill)
            .height(Length::Fill)
            .spacing(2.0),
        section_footer_row(model),
    ]
    .width(Length::Fill)
    .spacing(4.0)
    .align_x(Horizontal::Left);

    let resize_handle = mouse_area(Space::new().width(RESIZE_HANDLE_WIDTH).height(Length::Fill))
        .on_press(Message::StartSidebarResize)
        .interaction(iced::mouse::Interaction::ResizingColumn);

    container(row![content, resize_handle])
        .id("sidebar_view")
        .width(model.sidebar_width.width())
        .height(Length::Fill)
        .boxed()
}

fn section_header_text(title: &'static str, model: &Fyndyr) -> Element<'static, Message> {
    container(
        text(title)
            .font(semibold_text_font(model))
            .size(11.5)
            .style(section_text_style),
    )
    .padding(Padding::new(20.0).bottom(5.0))
    .boxed()
}

fn section_footer_row(model: &Fyndyr) -> Element<'static, Message> {
    let footer_color = Surfaces::of(&model.settings.theme()).secondary_text;
    container(
        row![
            text(FONT_ICON).font(ICON_FONT).size(12).color(footer_color),
            text(model.settings.font_family_name.clone())
                .size(10)
                .color(footer_color),
            text("in").size(10).color(footer_color),
            text(THEME_ICON)
                .font(ICON_FONT)
                .size(12)
                .color(footer_color),
            text(model.settings.theme_name.clone())
                .size(10)
                .color(footer_color),
        ]
        .align_y(Vertical::Bottom)
        .spacing(4.0)
        .padding(Padding::new(10.0)),
    )
    .width(Length::Fill)
    .align_x(Horizontal::Center)
    .boxed()
}
