use crate::app::message::{DiskMessage, Message};
use crate::app::model::Fyndyr;
use crate::hosts::disk_actions::DiskAction;
use crate::hosts::drive::Drive;
use crate::message_handlers::disk::selected_disk_actions;
use crate::ui::fonts::{semibold_text_font, text_font, ICON_FONT};
use crate::ui::hover::event::HoverEvent;
use crate::ui::hover::target::HoverTarget;
use crate::ui::icons::{
    drive_icon, DRIVE_INFO_ICON, EJECT_ICON, ERASE_BADGE_ICON, ERASE_ICON, FIRST_AID_ICON,
    MOUNT_ICON, REFRESH_ICON, UNMOUNT_ICON,
};
use crate::ui::navigation::content::{TOOLBAR_BUTTON_SIZE, TOOLBAR_LABEL_SIZE};
use crate::ui::navigation::title::captioned_navigation_row;
use crate::ui::styles::{
    active_default_button_style, capacity_container_style, disabled_caption_style,
    drive_detail_table_style, free_capacity_style, grouped_buttons_style, icon_tile_style,
    rule_style, secondary_text_style, toolbar_button_style, usage_legend_free_style,
    usage_legend_used_style, used_capacity_style, TileState,
};
use crate::ui::surfaces::{selection_colors, Surfaces};
use crate::utils::format_size;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::rule;
use iced::widget::{button, column, container, mouse_area, row, scrollable, stack, text, Row};
use iced::Length::FillPortion;
use iced::{Element, Length, Padding, Theme, Widget};

pub fn host_view(model: &Fyndyr) -> Element<'_, Message> {
    let mut content = column![].spacing(4).align_x(Horizontal::Center);

    content = content.push(navigation(model));

    let Some(host) = model.active_host() else {
        return container(content).boxed();
    };

    if !host.drives.is_empty() {
        content = content.push(
            scrollable(column![main_heading(model), main_content(model)].spacing(4))
                .width(Length::Fill)
                .height(Length::Fill)
                .boxed(),
        );
    }

    container(content)
        .align_top(Length::Fill)
        .center_x(Length::Fill)
        .padding(Padding::new(0.0).bottom(20.0))
        .boxed()
}

/// Width of each Disk Utility toolbar button.
const TOOL_WIDTH: f32 = 60.0;
const TOOL_SPACING: f32 = 2.0;

/// Returns one toolbar button with its glyph and caption; `busy` shows it as working.
struct Tool {
    icon: char,
    /// A small glyph over the icon's lower left (Erase's x).
    badge: Option<char>,
    label: &'static str,
    message: Option<Message>,
    active: bool,
}

/// Returns Disk Utility's toolbar: First Aid, Erase, Mount or Unmount, Eject, Info, Refresh.
/// Remote hosts only get Info (see `hosts::disk_actions`); Erase is for removable volumes on Linux only (see `hosts::erase`).
fn navigation(model: &Fyndyr) -> Element<'_, Message> {
    let host = model.active_host().cloned().unwrap_or_default();
    let drive = host.active_drive.clone();
    let actions = selected_disk_actions(model);
    let run = |action: DiskAction| {
        Message::Disk(DiskMessage::Run {
            action,
            drive: drive.clone(),
        })
    };

    let mount = if drive.unmounted {
        Tool {
            icon: MOUNT_ICON,
            badge: None,
            label: "Mount",
            message: actions.mount.then(|| run(DiskAction::Mount)),
            active: model.disk_action == Some(DiskAction::Mount),
        }
    } else {
        Tool {
            icon: UNMOUNT_ICON,
            badge: None,
            label: "Unmount",
            message: actions.unmount.then(|| run(DiskAction::Unmount)),
            active: model.disk_action == Some(DiskAction::Unmount),
        }
    };
    let tools = [
        Tool {
            icon: FIRST_AID_ICON,
            badge: None,
            label: "First Aid",
            message: actions.first_aid.then(|| {
                Message::Disk(DiskMessage::FirstAid {
                    drive: drive.clone(),
                })
            }),
            active: model.disk_action == Some(DiskAction::FirstAid),
        },
        Tool {
            icon: ERASE_ICON,
            badge: Some(ERASE_BADGE_ICON),
            label: "Erase",
            message: actions.erase.then(|| {
                Message::Disk(DiskMessage::Erase {
                    drive: drive.clone(),
                })
            }),
            active: model.disk_action == Some(DiskAction::Erase),
        },
        mount,
        Tool {
            icon: EJECT_ICON,
            badge: None,
            label: "Eject",
            message: actions.eject.then(|| run(DiskAction::Eject)),
            active: model.disk_action == Some(DiskAction::Eject),
        },
        Tool {
            icon: DRIVE_INFO_ICON,
            badge: None,
            label: "Info",
            message: actions.info.then(|| {
                Message::Disk(DiskMessage::Info {
                    drive: drive.clone(),
                })
            }),
            active: false,
        },
        Tool {
            icon: REFRESH_ICON,
            badge: None,
            label: "Refresh",
            message: Some(Message::RefreshHost { host }),
            active: model.is_refreshing_host,
        },
    ];

    let width = tools.len() as f32 * (TOOL_WIDTH + TOOL_SPACING) - TOOL_SPACING;
    let mut buttons = Row::new().spacing(TOOL_SPACING).align_y(Vertical::Center);
    let mut captions = Row::new().spacing(TOOL_SPACING);
    for tool in tools {
        let enabled = tool.message.is_some();
        captions = captions.push(
            text(tool.label)
                .size(TOOLBAR_LABEL_SIZE)
                .style(if enabled {
                    secondary_text_style
                } else {
                    disabled_caption_style
                })
                .width(TOOL_WIDTH)
                .align_x(Horizontal::Center)
                .wrapping(text::Wrapping::None),
        );
        buttons = buttons.push(
            container(tool_button(tool))
                .width(TOOL_WIDTH)
                .align_x(Horizontal::Center),
        );
    }

    let top = captioned_navigation_row(model, buttons.boxed(), captions.boxed(), width);

    column![top].spacing(4).width(Length::Fill).boxed()
}

/// Returns a round button holding the tool's glyph, like Disk Utility's.
fn tool_button<'a>(tool: Tool) -> Element<'a, Message> {
    let size = TOOLBAR_BUTTON_SIZE + 4.0;
    let glyph = |icon: char, size: f32| {
        text(icon.to_string())
            .font(ICON_FONT)
            .size(size)
            .width(Length::Fill)
            .height(Length::Fill)
    };
    let icon: Element<'a, Message> = match tool.badge {
        None => glyph(tool.icon, 16.0)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center)
            .boxed(),

        Some(badge) => stack![
            container(
                glyph(tool.icon, 15.0)
                    .align_x(Horizontal::Center)
                    .align_y(Vertical::Center)
            )
            .padding(Padding::new(0.0).left(3.0).bottom(3.0)),
            container(
                glyph(badge, 10.0)
                    .align_x(Horizontal::Left)
                    .align_y(Vertical::Bottom)
            )
            .padding(Padding::new(0.0).left(7.0).bottom(4.0)),
        ]
        .boxed(),
    };
    toolbar_group(row![button(icon)
        .width(size)
        .height(size)
        .padding(0)
        .on_press_maybe(tool.message)
        .style(if tool.active {
            active_default_button_style
        } else {
            toolbar_button_style
        })])
}

/// Volume tile size: a 48px drive icon, its name and drive type.
const VOLUME_TILE_WIDTH: f32 = 132.0;
const VOLUME_TILE_HEIGHT: f32 = 98.0;

/// Returns the host's volumes as tiles: click selects, double-click or Enter opens.
fn main_heading(model: &Fyndyr) -> Element<'_, Message> {
    let Some(host) = model.active_host() else {
        return container(text(format!("No host for ip: {:?}", model.host_ip))).boxed();
    };

    let tiles = host
        .drives
        .iter()
        .map(|drive| volume_tile(drive, drive == &host.active_drive, model))
        .collect::<Row<Element<'_, Message>>>()
        .spacing(12)
        .wrap()
        .vertical_spacing(12);

    let volumes_column = column![
        row![text("Double-click or press Return to open")
            .size(11)
            .style(secondary_text_style),]
        .spacing(8)
        .align_y(Vertical::Center),
        tiles,
        row![rule::horizontal(0.25).style(rule_style)].width(Length::Fill),
    ]
    .spacing(12)
    .align_x(Horizontal::Center)
    .width(Length::Fill);

    container(volumes_column)
        .align_top(Length::Shrink)
        .width(Length::Fill)
        .padding(Padding::new(4.0).left(28.0).right(28.0))
        .boxed()
}

/// Returns the selected volume's details.
fn main_content(model: &Fyndyr) -> Element<'_, Message> {
    let mut content = column![]
        .padding(Padding::new(20.0))
        .align_x(Horizontal::Center);

    content = content
        .push(drive_detail_header(model))
        .push(capacity_bar(model))
        .push(drive_detail_table(model));

    container(content)
        .align_top(Length::Shrink)
        .center_x(Length::Fill)
        .boxed()
}

/// Returns one volume tile: its icon, name and drive type.
fn volume_tile<'a>(drive: &Drive, selected: bool, model: &'a Fyndyr) -> Element<'a, Message> {
    let hover_key = drive_hover_key(drive);
    let state = TileState {
        selected,
        hovered: model.drive_hover.as_deref() == Some(hover_key.as_str()),
        ..TileState::default()
    };
    let surfaces = Surfaces::of(&model.settings.theme());
    let secondary = if selected {
        selection_colors(&model.settings.theme(), model.window_focused).1
    } else {
        surfaces.secondary_text
    };

    let label = drive.volume_label();
    let description = if drive.unmounted {
        "Not Mounted".to_string()
    } else {
        drive.type_description()
    };

    let content = column![
        container(
            drive_icon(drive)
                .svg()
                .width(32)
                .height(32)
                .opacity(volume_opacity(drive))
        )
        .align_y(Vertical::Bottom),
        text(label)
            .font(if selected {
                semibold_text_font(model)
            } else {
                text_font(model)
            })
            .size(13)
            .width(Length::Fill)
            .align_x(Horizontal::Center)
            .wrapping(text::Wrapping::None),
        text(description)
            .size(11)
            .color(secondary)
            .width(Length::Fill)
            .align_x(Horizontal::Center)
            .wrapping(text::Wrapping::None),
    ]
    .spacing(2)
    .align_x(Horizontal::Center);

    let tile = container(content)
        .width(Length::Fixed(VOLUME_TILE_WIDTH))
        .height(Length::Fixed(VOLUME_TILE_HEIGHT))
        .padding(Padding::new(8.0))
        .clip(true)
        .style({
            let focused = model.window_focused;
            move |theme: &Theme| volume_tile_style(theme, state, focused)
        });

    mouse_area(tile)
        .on_press(Message::SelectDrive {
            drive: drive.clone(),
        })
        .on_double_click(Message::OpenDrive {
            drive: drive.clone(),
        })
        .on_enter(Message::Hover {
            target: HoverTarget::Drive(hover_key.clone()),
            event: HoverEvent::Enter,
        })
        .on_exit(Message::Hover {
            target: HoverTarget::Drive(hover_key),
            event: HoverEvent::Exit,
        })
        .interaction(iced::mouse::Interaction::Pointer)
        .boxed()
}

/// Returns the hover identity: the mount point, or the device, so unmounted volumes don't share one.
fn drive_hover_key(drive: &Drive) -> String {
    if drive.mount_point.is_empty() {
        drive.name.clone()
    } else {
        drive.mount_point.clone()
    }
}

/// Returns whether the volume is unmounted, which is drawn faded like Disk Utility.
fn volume_opacity(drive: &Drive) -> f32 {
    if drive.unmounted {
        0.5
    } else {
        1.0
    }
}

/// Returns a volume tile's style, with the icon view's highlight when selected or hovered.
fn volume_tile_style(theme: &Theme, state: TileState, focused: bool) -> container::Style {
    if state.selected || state.hovered {
        return icon_tile_style(theme, state, focused);
    }
    container::Style {
        background: None,
        ..icon_tile_style(theme, state, focused)
    }
}

fn drive_detail_header<'a>(model: &Fyndyr) -> Element<'a, Message> {
    let Some(host) = model.active_host() else {
        return container(text("No host connected for drive detail header")).boxed();
    };

    let drive = host.active_drive.clone();

    let space_text = format_size(drive.total_space);

    let kind = if drive.unmounted {
        "Not Mounted".to_string()
    } else {
        drive.type_description()
    };
    let device = drive.device_id();
    let drive_info = if drive.volume_label() == device {
        kind
    } else if kind.is_empty() {
        device
    } else {
        format!("{device}  \u{b7}  {kind}")
    };

    container(
        row![
            row![
                drive_icon(&drive)
                    .svg()
                    .width(185.0)
                    .height(185.0)
                    .opacity(volume_opacity(&drive)),
                column![
                    text(drive.volume_label())
                        .font(semibold_text_font(model))
                        .size(25)
                        .width(300)
                        .align_x(Horizontal::Left),
                    text(drive_info).size(15).align_x(Horizontal::Left),
                ]
            ]
            .align_y(Vertical::Center)
            .width(FillPortion(4)),
            container(column![text(space_text).font(text_font(model)).size(16)])
                .align_right(Length::Shrink)
                .padding(Padding::new(10.0).left(20).right(20))
                .style(capacity_container_style)
        ]
        .padding(Padding::new(20.0))
        .align_y(Vertical::Center),
    )
    .padding(Padding::new(20.0))
    .width(Length::Fill)
    .boxed()
}

fn capacity_bar<'a>(model: &Fyndyr) -> Element<'a, Message> {
    let Some(host) = model.active_host() else {
        return container(text("No host connected for capacity bar")).boxed();
    };
    let drive = host.active_drive.clone();

    // Remote drives often report 0 space
    if drive.total_space == 0 {
        return empty_capacity_bar(model);
    }

    let used_space = drive.total_space.saturating_sub(drive.available_space);
    let used_percent = (used_space as f32 / drive.total_space as f32) * 100.0;
    let free_percent = 100.0 - used_percent;

    let capacity_column = column![
        row![
            container(
                text(format!("{:.1}%", used_percent))
                    .size(13)
                    .font(semibold_text_font(model))
                    .color(Surfaces::of(&model.settings.theme()).selection_text)
            )
            .center_x(Length::FillPortion(used_percent.max(5.0) as u16))
            .center_y(Length::Fixed(28.0))
            .style(used_capacity_style),
            container(text(format!("{:.1}%", free_percent)).size(13))
                .center_x(Length::FillPortion(free_percent.max(5.0) as u16))
                .center_y(Length::Fixed(28.0))
                .style(free_capacity_style),
        ]
        .spacing(0),
        row![
            legend_item(
                model,
                "Used",
                format_size(used_space),
                usage_legend_used_style
            ),
            legend_item(
                model,
                "Free",
                format_size(drive.available_space),
                usage_legend_free_style
            ),
        ]
        .spacing(40)
        .padding(Padding::new(0.0).left(40).right(40)),
    ]
    .width(Length::Fill)
    .spacing(12.0);

    container(capacity_column).width(Length::Fill).boxed()
}

fn drive_detail_table(model: &Fyndyr) -> Element<'_, Message> {
    let Some(host) = model.active_host() else {
        return container(text("No host connected for drive detail table")).boxed();
    };
    let drive = host.active_drive.clone();
    let total_space = drive.total_space;
    let available_space = drive.available_space;
    let used_space = total_space - available_space;
    let text_size = 12;

    let new_content = container(row![
        column![
            row![
                text("Device:")
                    .size(text_size)
                    .width(Length::FillPortion(1)),
                text(drive.device_id())
                    .size(text_size)
                    .align_x(Horizontal::Right)
                    .width(Length::FillPortion(1)),
            ]
            .width(Length::Fill),
            row![rule::horizontal(0.5).style(rule_style)],
            row![
                text("Type:").size(text_size).width(Length::FillPortion(1)),
                text(drive.drive_type.clone())
                    .size(text_size)
                    .align_x(Horizontal::Right)
                    .width(Length::FillPortion(1)),
            ]
            .width(Length::Fill),
            row![rule::horizontal(0.5).style(rule_style)],
            row![
                text("Mount Point:")
                    .size(text_size)
                    .width(Length::FillPortion(1)),
                text(if drive.unmounted {
                    "Not mounted".to_string()
                } else {
                    drive.mount_point.clone()
                })
                .size(text_size)
                .align_x(Horizontal::Right)
                .width(Length::FillPortion(1)),
            ]
            .width(Length::Fill),
        ]
        .width(Length::Fill)
        .spacing(10),
        column![rule::vertical(0.5).style(rule_style)]
            .width(20)
            .align_x(Horizontal::Center),
        column![
            row![
                text("Capacity:")
                    .size(text_size)
                    .width(Length::FillPortion(1)),
                text(format_size(drive.total_space))
                    .size(text_size)
                    .align_x(Horizontal::Right)
                    .width(Length::FillPortion(1)),
            ]
            .width(Length::Fill),
            row![rule::horizontal(0.5).style(rule_style)],
            row![
                text("Available:")
                    .size(text_size)
                    .width(Length::FillPortion(1)),
                text(format_size(drive.available_space))
                    .size(text_size)
                    .align_x(Horizontal::Right)
                    .width(Length::FillPortion(1)),
            ]
            .width(Length::Fill),
            row![rule::horizontal(0.5).style(rule_style)],
            row![
                text("Used:").size(text_size).width(Length::FillPortion(1)),
                text(format_size(used_space))
                    .size(text_size)
                    .align_x(Horizontal::Right)
                    .width(Length::FillPortion(1)),
            ]
            .width(Length::Fill),
        ]
        .width(Length::Fill)
        .spacing(10),
    ])
    .height(Length::Shrink)
    .center_x(700)
    .padding(Padding::new(10.0))
    .style(drive_detail_table_style);

    container(new_content)
        .center_x(Length::Fill)
        .padding(Padding::new(50.0).right(100).left(100))
        .boxed()
}

fn legend_item<'a>(
    model: &Fyndyr,
    label: &'a str,
    size_text: String,
    legend_style: impl Fn(&Theme) -> container::Style + 'a,
) -> Element<'a, Message> {
    row![
        container(text(""))
            .width(Length::Fixed(14.0))
            .height(Length::Fixed(14.0))
            .style(legend_style),
        column![
            text(label).font(semibold_text_font(model)).size(12.0),
            text(size_text)
                .color(model.settings.theme().palette().background.base.text)
                .size(12.0),
        ]
        .spacing(2),
    ]
    .spacing(8)
    .align_y(Vertical::Center)
    .boxed()
}

fn empty_capacity_bar<'a>(model: &Fyndyr) -> Element<'a, Message> {
    container(
        column![
            text("Capacity information unavailable")
                .size(13)
                .color(model.settings.theme().palette().background.strong.text),
            text("Remote drives typically do not report usage")
                .size(12)
                .color(model.settings.theme().palette().background.strong.text),
        ]
        .spacing(5)
        .align_x(Horizontal::Center),
    )
    .width(Length::Fill)
    .padding(20)
    .boxed()
}

fn toolbar_group(content: Row<Element<'_, Message>>) -> Element<'_, Message> {
    container(content)
        .padding(1)
        .style(grouped_buttons_style)
        .boxed()
}
