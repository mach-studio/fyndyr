use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::kind::Kind;
use crate::message_handlers::drop::accepts_drop;
use crate::ui::fonts::{text_font, ICON_FONT};
use crate::ui::footer::format::{breadcrumb, elide, items_text, status_text, PathComponent};
use crate::ui::hover::event::HoverEvent;
use crate::ui::hover::target::HoverTarget;
use crate::ui::icons::{LOCAL_HOST_ICON, NETWORK_ICON, REMOTE_HOST_ICON, TRASH_FILE_ICON};
use crate::ui::path::icon::size::IconSize;
use crate::ui::path::path_type::PathType;
use crate::ui::sidebar::selection::SidebarSelection;
use crate::ui::styles::{path_step_style, toolbar_background_style};
use crate::ui::surfaces::Surfaces;
use crate::ui::table::widgets::heading_separator;
use iced::alignment::Vertical;
use iced::mouse::Interaction;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, mouse_area, row, slider, space, text};
use iced::{Background, Border, Color, Element, Length, Padding, Theme, Widget};
use std::sync::LazyLock;
use sysinfo::System;

const FOOTER_TEXT_SIZE: f32 = 11.0;
const FOOTER_ROW_HEIGHT: f32 = 22.0;
const FOOTER_SIDE_PADDING: f32 = 12.0;
const CRUMB_ICON_SIZE: f32 = 13.0;

// Rough character width at the footer text size, for eliding the path bar
const FOOTER_CHAR_WIDTH: f32 = 6.5;

// The slider's width is kept on both sides so the status text stays centered
const SLIDER_AREA_WIDTH: f32 = 140.0;
const SLIDER_TRACK_WIDTH: f32 = 80.0;
const SLIDER_HEIGHT: f32 = 14.0;
const SLIDER_HANDLE_RADIUS: f32 = 6.0;
const SLIDER_RAIL_WIDTH: f32 = 3.0;

const SMALL_GLYPH: f32 = 7.0;
const LARGE_GLYPH: f32 = 11.0;
const SLIDER_SPACING: f32 = 6.0;

static LOCAL_HOST_NAME: LazyLock<String> =
    LazyLock::new(|| System::host_name().unwrap_or_else(|_| "localhost".to_string()));

/// Returns the Finder-style footer: the path bar, then the item count and free space.
pub fn footer_view(model: &Fyndyr) -> Element<'_, Message> {
    let (crumbs, root_icon, status) = footer_contents(model);

    let path_bar = container(path_bar(crumbs, root_icon, model))
        .height(FOOTER_ROW_HEIGHT)
        .width(Length::Fill)
        .align_y(Vertical::Center)
        .padding(Padding::new(0.0).horizontal(FOOTER_SIDE_PADDING));

    let status_text = container(footer_text(status, model))
        .center_x(Length::Fill)
        .align_y(Vertical::Center);
    let status_row: Element<'_, Message> = if shows_icon_size_slider(model) {
        row![
            space().width(SLIDER_AREA_WIDTH),
            status_text,
            icon_size_slider(model)
        ]
        .align_y(Vertical::Center)
        .boxed()
    } else {
        status_text.boxed()
    };
    let status_bar = container(status_row)
        .height(FOOTER_ROW_HEIGHT)
        .width(Length::Fill)
        .align_y(Vertical::Center);

    container(column![
        heading_separator(),
        path_bar,
        heading_separator(),
        status_bar
    ])
    .width(Length::Fill)
    .style(toolbar_background_style)
    .boxed()
}

/// Shown instead of the item count until a folder's first listing arrives.
const LOADING_TEXT: &str = "Loading\u{2026}";

/// Returns the path bar, its first step's icon, and the status text for the current selection.
fn footer_contents(model: &Fyndyr) -> (Vec<PathComponent>, char, String) {
    let single = |label: &str| {
        vec![PathComponent {
            label: label.to_string(),
            path: Default::default(),
        }]
    };
    let drives = || model.active_host().map_or(0, |host| host.drives.len());

    match &model.selected_sidebar {
        SidebarSelection::Favorite(..) => {
            let path = &model.active_entry.path;
            let is_remote = !model.file_system.is_local();
            let (root_label, root_icon) = if is_remote {
                let name = model.active_host().map(|host| host.name.clone());
                (
                    name.unwrap_or_else(|| model.host_ip.clone()),
                    REMOTE_HOST_ICON,
                )
            } else {
                (LOCAL_HOST_NAME.clone(), LOCAL_HOST_ICON)
            };
            let status = if model.search.is_active() {
                items_text(shown_count(&model.search.results, model))
            } else if model.is_folder_loading() {
                LOADING_TEXT.to_string()
            } else {
                let available = if is_remote {
                    None
                } else {
                    model.available_space
                };
                status_text(shown_count(&model.file_system_entries, model), available)
            };
            (breadcrumb(path, &root_label), root_icon, status)
        }
        SidebarSelection::Trash => (
            single("Trash"),
            TRASH_FILE_ICON,
            if model.is_folder_loading() {
                LOADING_TEXT.to_string()
            } else {
                items_text(shown_count(&model.file_system_entries, model))
            },
        ),
        SidebarSelection::Network => (
            single("Network"),
            NETWORK_ICON,
            items_text(model.devices.len()),
        ),
        SidebarSelection::Host => (
            single(&LOCAL_HOST_NAME),
            LOCAL_HOST_ICON,
            items_text(drives()),
        ),
        SidebarSelection::RemoteHost(..) => {
            let name = model.active_host().map(|host| host.name.clone());
            (
                single(&name.unwrap_or_else(|| model.host_ip.clone())),
                REMOTE_HOST_ICON,
                items_text(drives()),
            )
        }
    }
}

/// Returns the entries the list shows, following the hidden and read-only settings.
fn shown_count(entries: &[crate::file_systems::entry::FileSystemEntry], model: &Fyndyr) -> usize {
    entries
        .iter()
        .filter(|entry| model.settings.show_hidden_files || !entry.is_hidden())
        .filter(|entry| model.settings.show_readonly_files || !entry.is_readonly())
        .count()
}

/// Returns each path bar step with its icon, separated by chevrons; clicking one opens it.
fn path_bar(crumbs: Vec<PathComponent>, root_icon: char, model: &Fyndyr) -> Element<'_, Message> {
    let available =
        model.window_size.width - model.sidebar_width.layout_width() - 2.0 * FOOTER_SIDE_PADDING;
    let max_chars = (available / FOOTER_CHAR_WIDTH).max(0.0) as usize;
    let crumbs = elide(crumbs, max_chars);
    let clickable = crumbs.len() > 1 || !crumbs[0].path.as_os_str().is_empty();
    let mut bar = row![].spacing(4).align_y(Vertical::Center);

    for (index, crumb) in crumbs.into_iter().enumerate() {
        if index > 0 {
            bar = bar.push(footer_text("\u{203a}".to_string(), model));
        }
        let icon: Element<'_, Message> = if index == 0 {
            text(root_icon.to_string())
                .font(ICON_FONT)
                .size(CRUMB_ICON_SIZE)
                .color(Surfaces::of(&model.settings.theme()).secondary_text)
                .boxed()
        } else {
            Kind::Folder.icon().view(CRUMB_ICON_SIZE, CRUMB_ICON_SIZE)
        };
        let step = row![icon, footer_text(crumb.label, model)]
            .spacing(4)
            .align_y(Vertical::Center);
        // Dragged items can be dropped on a step, into that folder
        let drop_target = model.path_segment_hover.as_ref() == Some(&crumb.path)
            && accepts_drop(&crumb.path, model);
        let step = container(step).style(move |theme: &Theme| path_step_style(theme, drop_target));
        bar = bar.push(if clickable {
            mouse_area(step)
                .on_press(Message::OpenPath {
                    path: crumb.path.clone(),
                })
                .on_release(Message::PathSegmentReleased {
                    path: crumb.path.clone(),
                })
                .on_enter(Message::Hover {
                    target: HoverTarget::PathSegment(crumb.path.clone()),
                    event: HoverEvent::Enter,
                })
                .on_exit(Message::Hover {
                    target: HoverTarget::PathSegment(crumb.path),
                    event: HoverEvent::Exit,
                })
                .interaction(Interaction::Pointer)
                .boxed()
        } else {
            step.boxed()
        });
    }
    bar.boxed()
}

fn footer_text<'a>(content: String, model: &Fyndyr) -> Element<'a, Message> {
    text(content)
        .size(FOOTER_TEXT_SIZE)
        .font(text_font(model))
        .color(Surfaces::of(&model.settings.theme()).secondary_text)
        .wrapping(Wrapping::None)
        .boxed()
}

/// Returns whether the icon size slider shows: a folder or the Trash, in icon view.
pub fn shows_icon_size_slider(model: &Fyndyr) -> bool {
    model.path_type == PathType::Icon
        && matches!(
            model.selected_sidebar,
            SidebarSelection::Favorite(..) | SidebarSelection::Trash
        )
}

/// Returns Finder's icon size slider, with one stop per size. Resizing is immediate.
fn icon_size_slider(model: &Fyndyr) -> Element<'_, Message> {
    let last = (IconSize::ALL.len() - 1) as u8;
    let track = slider(0..=last, model.icon_size.step(), |step| {
        Message::SetIconSize {
            size: IconSize::from_step(step),
        }
    })
    .step(1u8)
    .width(SLIDER_TRACK_WIDTH)
    .height(SLIDER_HEIGHT)
    .style(icon_size_slider_style);

    container(
        row![size_glyph(SMALL_GLYPH), track, size_glyph(LARGE_GLYPH)]
            .spacing(SLIDER_SPACING)
            .align_y(Vertical::Center),
    )
    .width(SLIDER_AREA_WIDTH)
    .align_right(SLIDER_AREA_WIDTH)
    .padding(Padding::new(0.0).right(FOOTER_SIDE_PADDING))
    .boxed()
}

/// Returns an outlined square standing for an icon, beside the slider.
fn size_glyph<'a>(size: f32) -> Element<'a, Message> {
    container(space())
        .width(size)
        .height(size)
        .style(|theme: &Theme| {
            let color = Surfaces::of(theme).secondary_text;
            container::Style {
                border: Border {
                    color,
                    width: 1.0,
                    radius: 1.5.into(),
                },
                ..Default::default()
            }
        })
        .boxed()
}

/// Returns a thin track in the separator color and a round thumb that brightens on hover.
fn icon_size_slider_style(theme: &Theme, status: slider::Status) -> slider::Style {
    let surfaces = Surfaces::of(theme);
    let rail = Background::Color(surfaces.column_divider);
    let handle = match status {
        slider::Status::Active => surfaces.text,
        slider::Status::Hovered | slider::Status::Dragged => surfaces.emphasis,
    };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (rail, rail),
            width: SLIDER_RAIL_WIDTH,
            border: Border {
                radius: (SLIDER_RAIL_WIDTH / 2.0).into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle {
                radius: SLIDER_HANDLE_RADIUS,
            },
            background: Background::Color(handle),
            border_width: 1.0,
            border_color: surfaces.separator,
        },
    }
}
