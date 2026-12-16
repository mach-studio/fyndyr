//! A centered title shared by every main view, drawn from the model alone, without listing or SFTP requests.
use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::ui::fonts::semibold_text_font;
use crate::ui::icons::{FolderKind, Icon};
use crate::ui::sidebar::selection::SidebarSelection;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, text, Space};
use iced::{Element, Length, Padding, Widget};
use std::path::Path;

const ICON_SIZE: f32 = 26.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitleIcon {
    Host,
    Network,
    Trash { empty: bool },
    Folder { kind: FolderKind, empty: bool },
}

impl TitleIcon {
    fn icon(self) -> Icon {
        match self {
            Self::Host => Icon::Host,
            Self::Network => Icon::Network,
            Self::Trash { empty: true } => Icon::TrashEmpty,
            Self::Trash { empty: false } => Icon::Trash,
            Self::Folder { kind, empty } => kind.icon(empty),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewTitle {
    pub icon: TitleIcon,
    /// Returns the short name for the toolbar and the OS window title.
    pub description: String,
    /// Returns the full location, shown when the short name is hovered.
    pub tooltip: String,
}

/// Returns the last path component, or the path itself when it has none (`/`).
pub fn folder_display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Returns what the OS title bar shows.
pub fn window_title(model: &Fyndyr) -> String {
    let name = title_for(model).description;
    if name.is_empty() {
        "Fyndyr".to_string()
    } else {
        name
    }
}

pub fn title_for(model: &Fyndyr) -> ViewTitle {
    match model.selected_sidebar {
        SidebarSelection::Host | SidebarSelection::RemoteHost(_) => {
            if let Some(host) = model.active_host() {
                let name = if host.name.is_empty() {
                    host.ip.clone()
                } else {
                    host.name.clone()
                };
                ViewTitle {
                    icon: TitleIcon::Host,
                    tooltip: name.clone(),
                    description: name,
                }
            } else {
                ViewTitle {
                    icon: TitleIcon::Host,
                    description: "Host".to_string(),
                    tooltip: "Host".to_string(),
                }
            }
        }
        SidebarSelection::Network => ViewTitle {
            icon: TitleIcon::Network,
            description: "Network".to_string(),
            tooltip: "Network".to_string(),
        },
        SidebarSelection::Trash => ViewTitle {
            icon: TitleIcon::Trash {
                empty: model.trash_is_empty,
            },
            description: "Trash".to_string(),
            tooltip: "Trash".to_string(),
        },
        SidebarSelection::Favorite(_) => {
            let path = model.operation_folder();
            let full = path.to_string_lossy().into_owned();
            ViewTitle {
                icon: TitleIcon::Folder {
                    kind: FolderKind::for_path(path, model.trash_is_empty),
                    empty: model.folder_is_known_empty(path),
                },
                description: folder_display_name(path),
                tooltip: full,
            }
        }
    }
}

pub fn view_title(model: &Fyndyr) -> Element<'_, Message> {
    let title = title_for(model);
    let label = row![
        title.icon.icon().view(ICON_SIZE, ICON_SIZE),
        text(title.description)
            .font(semibold_text_font(model))
            .size(16)
            .wrapping(text::Wrapping::None)
            .boxed(),
    ]
    .spacing(10)
    .align_y(Vertical::Center);

    // Clips long paths to the center space left by equal side columns
    container(label)
        .width(Length::Fill)
        .height(40)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center)
        .clip(true)
        .boxed()
}

/// Returns the shared toolbar: buttons and title in the first row, captions in a second so they can't shift the buttons.
pub fn navigation_row<'a>(
    model: &'a Fyndyr,
    actions: Element<'a, Message>,
    actions_label: Option<&'a str>,
) -> Element<'a, Message> {
    toolbar(model, actions, ActionCaption::Label(actions_label), false)
}

/// Returns the host's toolbar: Disk Utility's buttons, each with its caption under it; `width` is the buttons' total width.
pub fn captioned_navigation_row<'a>(
    model: &'a Fyndyr,
    actions: Element<'a, Message>,
    captions: Element<'a, Message>,
    width: f32,
) -> Element<'a, Message> {
    toolbar(
        model,
        actions,
        ActionCaption::Each { captions, width },
        false,
    )
}

/// What sits under the toolbar's actions.
enum ActionCaption<'a> {
    /// One label under the whole group ("View"), or none.
    Label(Option<&'a str>),
    /// A caption under each button, laid out by the caller to `width`.
    Each {
        captions: Element<'a, Message>,
        width: f32,
    },
}

/// Folder and Trash actions are the View selector followed by Search.
pub fn folder_navigation_row<'a>(
    model: &'a Fyndyr,
    view: Element<'a, Message>,
) -> Element<'a, Message> {
    toolbar(model, view, ActionCaption::Label(Some("View")), true)
}

fn toolbar<'a>(
    model: &'a Fyndyr,
    actions: Element<'a, Message>,
    caption: ActionCaption<'a>,
    with_search: bool,
) -> Element<'a, Message> {
    use crate::ui::navigation::content::TOOLBAR_LABEL_SIZE;
    use crate::ui::styles::secondary_text_style;

    let layout = crate::ui::navigation::layout::for_model(model);
    // Mirrors the captioned buttons' width on the left to keep the title centered
    let side_width = match &caption {
        ActionCaption::Each { width, .. } => width.max(160.0),
        ActionCaption::Label(_) => 160.0,
    };
    let left_width = if with_search { layout.left } else { side_width };
    let right_width = if with_search {
        layout.right
    } else {
        side_width
    };
    let (actions_label, each_caption) = match caption {
        ActionCaption::Label(label) => (label, None),
        ActionCaption::Each { captions, .. } => (None, Some(captions)),
    };
    const SECTION_WIDTH: f32 = 100.0;
    const CONTROL_HEIGHT: f32 = 40.0;

    let history = container(crate::ui::navigation::history::history_buttons(model))
        .width(SECTION_WIDTH)
        .height(CONTROL_HEIGHT)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center);
    let history = container(history)
        .width(left_width)
        .align_x(Horizontal::Left);

    let actions = if actions_label.is_some() {
        container(actions)
            .width(SECTION_WIDTH)
            .align_x(Horizontal::Center)
    } else {
        container(actions)
            .width(right_width)
            .align_x(Horizontal::Right)
    };
    let actions: Element<'a, Message> = if with_search {
        row![
            actions.boxed(),
            crate::ui::search::field::search_field(model)
        ]
        .spacing(crate::ui::navigation::layout::ACTION_GAP)
        .align_y(Vertical::Center)
        .boxed()
    } else {
        actions.boxed()
    };
    let actions = container(actions)
        .width(right_width)
        .height(CONTROL_HEIGHT)
        .align_x(Horizontal::Right)
        .align_y(Vertical::Center)
        .clip(true);

    let controls =
        row![history.boxed(), view_title(model), actions.boxed()].align_y(Vertical::Center);

    let history_caption = container(
        text("Back / Forward")
            .size(TOOLBAR_LABEL_SIZE)
            .style(secondary_text_style)
            .width(SECTION_WIDTH)
            .align_x(Horizontal::Center),
    )
    .width(left_width)
    .align_x(Horizontal::Left);

    let view_caption = text(actions_label.unwrap_or(""))
        .size(TOOLBAR_LABEL_SIZE)
        .style(secondary_text_style)
        .width(SECTION_WIDTH)
        .align_x(Horizontal::Center);
    let action_caption: Element<'a, Message> = if let Some(captions) = each_caption {
        captions
    } else if with_search {
        row![
            view_caption.boxed(),
            text("Search")
                .size(TOOLBAR_LABEL_SIZE)
                .style(secondary_text_style)
                .width(layout.search)
                .align_x(Horizontal::Center)
                .boxed(),
        ]
        .spacing(crate::ui::navigation::layout::ACTION_GAP)
        .boxed()
    } else {
        view_caption.boxed()
    };
    let action_caption = container(action_caption)
        .width(right_width)
        .align_x(Horizontal::Right);

    let captions = row![
        history_caption.boxed(),
        Space::new().width(Length::Fill).boxed(),
        action_caption.boxed(),
    ]
    .height(18);

    container(column![controls.boxed(), captions.boxed()])
        .width(Length::Fill)
        .padding(Padding::new(0.0).horizontal(20.0).bottom(10.0))
        .boxed()
}
