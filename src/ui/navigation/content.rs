use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::ui::fonts::ICON_FONT;
use crate::ui::icons::{COLUMN_VIEW_ICON, ICON_VIEW_ICON, LIST_VIEW_ICON};
use crate::ui::navigation::title::folder_navigation_row;
use crate::ui::path::path_type::PathType;
use crate::ui::styles::{active_default_button_style, default_button_style, grouped_buttons_style};
use iced::alignment::Horizontal;
use iced::alignment::Vertical;
use iced::widget::{button, container, row, text, Row};
use iced::Pixels;
use iced::{Element, Length, Padding, Widget};

pub const TOOLBAR_BUTTON_SIZE: f32 = 28.0;
pub const TOOLBAR_GROUP_PADDING: f32 = 2.0;
pub const TOOLBAR_GROUP_SPACING: f32 = 0.0;
pub const TOOLBAR_ICON_SIZE: Pixels = Pixels(14.0);
pub const TOOLBAR_LABEL_SIZE: Pixels = Pixels(12.0);

#[derive(Debug, Clone, Copy)]
enum ToolbarStyle {
    Active,
    Inactive,
}

pub fn navigation_content(model: &Fyndyr) -> Element<'_, Message> {
    folder_navigation_row(model, view_selector(model))
}

fn view_selector(model: &Fyndyr) -> Element<'_, Message> {
    toolbar_group(
        row![
            toolbar_button(
                ICON_VIEW_ICON,
                Message::TogglePathType {
                    mode: PathType::Icon,
                },
                if model.path_type == PathType::Icon {
                    ToolbarStyle::Active
                } else {
                    ToolbarStyle::Inactive
                },
                model
            ),
            toolbar_button(
                LIST_VIEW_ICON,
                Message::TogglePathType {
                    mode: PathType::List,
                },
                if model.path_type == PathType::List {
                    ToolbarStyle::Active
                } else {
                    ToolbarStyle::Inactive
                },
                model
            ),
            toolbar_button(
                COLUMN_VIEW_ICON,
                Message::TogglePathType {
                    mode: PathType::Column
                },
                if model.path_type == PathType::Column {
                    ToolbarStyle::Active
                } else {
                    ToolbarStyle::Inactive
                },
                model
            ),
        ],
        3,
    )
}

fn toolbar_button<'a>(
    icon: char,
    message: impl Into<Option<Message>>,
    style: ToolbarStyle,
    _model: &Fyndyr,
) -> Element<'a, Message> {
    let button = button(
        text(icon)
            .font(ICON_FONT)
            .size(TOOLBAR_ICON_SIZE)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
    )
    .width(TOOLBAR_BUTTON_SIZE)
    .height(TOOLBAR_BUTTON_SIZE)
    .on_press_maybe(message.into());

    match style {
        ToolbarStyle::Active => button.style(active_default_button_style),
        ToolbarStyle::Inactive => button.style(default_button_style),
    }
    .boxed()
}

fn toolbar_group(content: Row<Element<'_, Message>>, buttons: usize) -> Element<'_, Message> {
    let (group_padding, group_width) = if buttons == 1 {
        (
            Padding::new(1.0).left(1.0).right(1.0),
            toolbar_group_width(buttons) + 2.0,
        )
    } else {
        (
            Padding::new(1.0).left(3.0).right(3.0),
            toolbar_group_width(buttons) + 6.0,
        )
    };

    container(content.spacing(TOOLBAR_GROUP_SPACING))
        .width(group_width)
        .padding(group_padding)
        .align_x(Horizontal::Center)
        .style(grouped_buttons_style)
        .boxed()
}

fn toolbar_group_width(buttons: usize) -> f32 {
    let button = TOOLBAR_BUTTON_SIZE;
    let spacing = TOOLBAR_GROUP_SPACING;

    buttons as f32 * button
        + (buttons.saturating_sub(1) as f32) * spacing
        + (TOOLBAR_GROUP_PADDING * 2.0)
}
