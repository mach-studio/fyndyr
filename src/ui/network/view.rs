use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::hosts::host::Host;
use crate::ui::colors::FyndyrColor;
use crate::ui::fonts::ICON_FONT;
use crate::ui::icons::{get_network_device_icon, REFRESH_ICON};
use crate::ui::navigation::title::navigation_row;
use crate::ui::styles::{
    active_default_button_style, default_button_style, grouped_buttons_style, list_background_style,
};
use crate::ui::surfaces::{fyndyr_accent, Surfaces};
use crate::ui::table::rows::{row_key, virtual_rows, ScrollWindow, ScrolledTable};
use crate::ui::table::widgets::{
    heading_separator, stripe, table_heading, table_row, table_row_frame,
};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, mouse_area, row, scrollable, text, Row};
use iced::{Element, Length, Widget};

const DEVICE_ICON_WIDTH: f32 = 26.0;
const DEVICE_ICON_SPACING: f32 = 4.0;

// Lines the Host heading up with the device name, past the icon
const HOST_HEADING_INSET: f32 = DEVICE_ICON_WIDTH + DEVICE_ICON_SPACING;

pub fn network_view(model: &Fyndyr) -> Element<'_, Message> {
    let mut content = column![].spacing(4).align_x(Horizontal::Center);

    content = content.push(navigation(model));

    if !model.devices.is_empty() {
        content = content.push(column![main_heading(model), main_content(model)].boxed());
    }

    container(content)
        .align_top(Length::Fill)
        .center_x(Length::Fill)
        .boxed()
}

fn navigation(model: &Fyndyr) -> Element<'_, Message> {
    let refresh_button = button(
        row![
            text(REFRESH_ICON.to_string()).font(ICON_FONT),
            text(if model.is_refreshing_network {
                "Refreshing..."
            } else {
                "Refresh"
            })
            .size(14.0),
        ]
        .spacing(10)
        .align_y(Vertical::Center),
    )
    .on_press(Message::RefreshNetwork)
    .style(if model.is_refreshing_network {
        active_default_button_style
    } else {
        default_button_style
    });

    navigation_row(model, toolbar_group(row![refresh_button]), None)
}

fn main_heading(model: &Fyndyr) -> Element<'_, Message> {
    column![
        table_heading(
            &model.network_column_widths,
            &model.sort_device_state,
            HOST_HEADING_INSET,
            |column| Message::SortDevices { column },
            |column| Message::StartNetworkColumnResize { column },
            model,
        ),
        heading_separator(),
    ]
    .boxed()
}

const ROW_HEIGHT: f32 = 26.0;
const ROW_SPACING: f32 = 1.0;

fn main_content(model: &Fyndyr) -> Element<'_, Message> {
    let theme = model.settings.theme();
    let surfaces = Surfaces::of(&theme);
    let ssh_color = fyndyr_accent(&theme).base.color;
    let devices = &model.devices;

    let rows = model.network_scroll.rows(
        devices.len(),
        ROW_HEIGHT + ROW_SPACING,
        model.window_size.height,
    );
    let (reported, count, height) = (
        model.network_scroll,
        devices.len(),
        model.window_size.height,
    );
    let content = virtual_rows(devices.len(), rows, ROW_HEIGHT, ROW_SPACING, |index| {
        let device = &devices[index];
        let is_ssh_host = device.port == 22;
        let host = Host::from(device);
        let text_color = if is_ssh_host {
            ssh_color
        } else {
            surfaces.text
        };

        let host_cell = row![
            text(get_network_device_icon(device))
                .font(ICON_FONT)
                .color(if is_ssh_host {
                    text_color
                } else {
                    FyndyrColor::TRANSPARENT
                })
                .size(22)
                .width(DEVICE_ICON_WIDTH)
                .align_x(Horizontal::Center),
            text(clean_device_name(device.name.clone()))
                .color(text_color)
                .size(13.0)
                .wrapping(Wrapping::None),
        ]
        .spacing(DEVICE_ICON_SPACING)
        .align_y(Vertical::Center);

        let row_content = table_row(
            &model.network_column_widths,
            [
                host_cell.boxed(),
                text(device.ip.clone()).color(text_color).size(13.0).boxed(),
                text(device.port).color(text_color).size(13.0).boxed(),
                text(device.fullname())
                    .size(13.0)
                    .wrapping(Wrapping::None)
                    .width(Length::Fill)
                    .boxed(),
            ],
        )
        .height(ROW_HEIGHT);

        let device_row = mouse_area(table_row_frame(
            row_content.boxed(),
            stripe(index, &surfaces),
            None,
        ))
        .on_press(if is_ssh_host {
            Message::LoginToHost { host }
        } else {
            Message::NotImplemented {
                free_text: "Non-SSH host pressed".to_string(),
            }
        });
        let key = row_key((&device.ip, device.port, &device.name));
        (key, device_row.boxed())
    });

    let list = scrollable(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .on_scroll(move |scroll| {
            let window = ScrollWindow::of(&scroll.viewport);
            reported
                .needs_report(&window, count, ROW_HEIGHT + ROW_SPACING, height)
                .then_some(Message::TableScrolled {
                    table: ScrolledTable::Devices,
                    window,
                })
        });

    container(list)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(list_background_style)
        .boxed()
}

fn clean_device_name(name: String) -> String {
    name.replace("._tcp.local.", "").replace(".local.", "")
}

fn toolbar_group(content: Row<Element<'_, Message>>) -> Element<'_, Message> {
    container(content)
        .padding(1)
        .style(grouped_buttons_style)
        .boxed()
}
