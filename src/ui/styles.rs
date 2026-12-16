use crate::ui::colors::FyndyrColor;
use crate::ui::surfaces::{fyndyr_accent, selection_colors, Surfaces};
use iced::border::Radius;
use iced::theme::palette::Pair;
use iced::widget::button;
use iced::widget::scrollable;
use iced::widget::{container, progress_bar, rule, text, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

/// Returns a rounded, faintly filled container style for grouped buttons.
pub fn grouped_buttons_style(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(theme.palette().background.weaker.color)),
        border: Border {
            color: theme.palette().background.base.text,
            width: 0.25,
            radius: Radius::new(30.0),
        },
        ..Default::default()
    }
}

/// Returns a button style whose text brightens on hover.
pub fn default_button_style(theme: &Theme, status: button::Status) -> button::Style {
    emphasis_button_style(theme, status, theme.palette().background.base.text)
}

/// Returns `default_button_style`, dimmed when disabled.
pub fn toolbar_button_style(theme: &Theme, status: button::Status) -> button::Style {
    let style = default_button_style(theme, status);
    if status == button::Status::Disabled {
        button::Style {
            text_color: style.text_color.scale_alpha(DISABLED_TEXT_ALPHA),
            ..style
        }
    } else {
        style
    }
}

const DISABLED_TEXT_ALPHA: f32 = 0.35;

/// Returns iced's primary button in Fyndyr blue with white text, in every theme.
pub fn accent_button_style(theme: &Theme, status: button::Status) -> button::Style {
    let accent = fyndyr_accent(theme);
    let style = button::primary(theme, status);
    let pair = match status {
        button::Status::Hovered => accent.strong,
        _ => accent.base,
    };
    let alpha = if matches!(status, button::Status::Disabled) {
        0.5
    } else {
        1.0
    };
    button::Style {
        background: Some(Background::Color(pair.color.scale_alpha(alpha))),
        text_color: pair.text.scale_alpha(alpha),
        ..style
    }
}

/// Returns `default_button_style`, in the accent color until hovered.
pub fn active_default_button_style(theme: &Theme, status: button::Status) -> button::Style {
    emphasis_button_style(theme, status, fyndyr_accent(theme).base.color)
}

fn emphasis_button_style(theme: &Theme, status: button::Status, color: Color) -> button::Style {
    button::Style {
        text_color: if status == button::Status::Hovered {
            Surfaces::of(theme).emphasis
        } else {
            color
        },
        ..Default::default()
    }
}

pub fn search_exit_button_style(theme: &Theme, _status: button::Status) -> button::Style {
    button::Style {
        background: Some(Background::Color(FyndyrColor::TRANSPARENT)),
        text_color: Surfaces::of(theme).secondary_text,
        ..Default::default()
    }
}

/// Returns the background style for an error message in a dialog.
pub fn error_banner_style(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Surfaces::of(theme).error_banner)),
        ..Default::default()
    }
}

/// Returns the style for lines between sections.
pub fn rule_style(theme: &Theme) -> rule::Style {
    rule::Style {
        color: theme.palette().background.weaker.text,
        radius: Radius::new(0.0),
        fill_mode: rule::FillMode::Full,
        snap: false,
    }
}

pub fn vertical_rule_spacer_style(_theme: &Theme) -> rule::Style {
    rule::Style {
        color: FyndyrColor::TRANSPARENT,
        radius: Radius::new(0.0),
        fill_mode: rule::FillMode::Full,
        snap: false,
    }
}

pub fn drop_target_rule_style(theme: &Theme) -> rule::Style {
    rule::Style {
        color: fyndyr_accent(theme).strong.color,
        radius: Radius::new(0.0),
        fill_mode: rule::FillMode::Padded(0),
        snap: false,
    }
}

/// Half the ring's 6px size, so it's a circle.
const DROP_INDICATOR_RING_RADIUS: f32 = 3.0;

/// Returns the ring style for the favorites drop indicator.
pub fn drop_indicator_ring_style(theme: &Theme) -> container::Style {
    container::Style {
        border: Border {
            color: fyndyr_accent(theme).strong.color,
            width: 1.5,
            radius: Radius::new(DROP_INDICATOR_RING_RADIUS),
        },
        ..Default::default()
    }
}

/// Returns the style for the "+" copy badge on dragged items.
pub fn drag_badge_style(theme: &Theme) -> container::Style {
    badge_style(theme.palette().success.base)
}

/// Returns the style for the drag count badge.
pub fn drag_count_badge_style(theme: &Theme) -> container::Style {
    badge_style(fyndyr_accent(theme).base)
}

fn badge_style(pair: Pair) -> container::Style {
    container::Style {
        background: Some(Background::Color(pair.color)),
        text_color: Some(pair.text),
        border: Border {
            radius: Radius::new(8.0),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Returns the style for the file list or icon grid while dragged items would drop into the shown folder.
pub fn list_drop_target_style(theme: &Theme) -> container::Style {
    let surfaces = Surfaces::of(theme);
    container::Style {
        border: Border {
            color: surfaces.accent,
            width: 2.0,
            radius: Radius::new(4.0),
        },
        ..list_background_style(theme)
    }
}

pub fn drag_overlay_style(theme: &Theme) -> container::Style {
    container::Style {
        text_color: Some(Surfaces::of(theme).emphasis),
        background: Some(Background::Color(theme.palette().background.base.color)),
        border: Border {
            color: theme.palette().background.base.text,
            width: 0.8,
            radius: Radius::new(8.0),
        },
        ..Default::default()
    }
}

pub fn used_capacity_style(theme: &Theme) -> container::Style {
    outlined_style(
        theme,
        fyndyr_accent(theme).base.color,
        Radius::new(0.0).bottom_left(6.0).top_left(6.0),
    )
}

pub fn free_capacity_style(theme: &Theme) -> container::Style {
    outlined_style(
        theme,
        theme.palette().background.weak.color,
        Radius::new(0.0).bottom_right(6.0).top_right(6.0),
    )
}

pub fn drive_detail_table_style(theme: &Theme) -> container::Style {
    outlined_style(
        theme,
        theme.palette().background.weak.color,
        Radius::new(4.0),
    )
}

pub fn usage_legend_used_style(theme: &Theme) -> container::Style {
    outlined_style(theme, fyndyr_accent(theme).base.color, Radius::new(15.0))
}

pub fn usage_legend_free_style(theme: &Theme) -> container::Style {
    outlined_style(
        theme,
        theme.palette().background.weak.color,
        Radius::new(15.0),
    )
}

/// Returns the drive capacity box style, filled and outlined in the text color.
fn outlined_style(theme: &Theme, color: Color, radius: Radius) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            color: theme.palette().background.base.text,
            width: 0.8,
            radius,
        },
        ..Default::default()
    }
}

pub fn capacity_container_style(theme: &Theme) -> container::Style {
    container::Style {
        border: Border {
            color: theme.palette().background.base.text,
            width: 1.0,
            radius: Radius::new(4.0),
        },
        ..Default::default()
    }
}

pub fn context_menu_item_style(theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Pressed => Some(Background::Color(theme.palette().background.strong.color)),
        button::Status::Hovered => {
            Some(Background::Color(theme.palette().background.stronger.color))
        }
        _ => Some(Background::Color(FyndyrColor::TRANSPARENT)),
    };
    button::Style {
        background,
        text_color: theme.palette().background.base.text,
        border: Border {
            radius: Radius::new(8.0),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn context_menu_item_disabled_style(theme: &Theme, _status: button::Status) -> button::Style {
    button::Style {
        text_color: theme.palette().background.weak.text,
        border: Border {
            radius: Radius::new(8.0),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn selected_column_path_style(theme: &Theme, focused: bool) -> container::Style {
    let (fill, ink) = selection_colors(theme, focused);
    container::Style {
        text_color: Some(ink),
        background: Some(Background::Color(fill)),
        border: Border {
            radius: Radius::new(15.0),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn inactive_column_path_style(theme: &Theme) -> container::Style {
    container::Style {
        text_color: Some(theme.palette().background.weakest.text),
        border: Border {
            radius: Radius::new(15.0),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn tree_triangle_style(theme: &Theme, _status: button::Status) -> button::Style {
    button::Style {
        text_color: theme.palette().background.base.text,
        ..Default::default()
    }
}

pub fn overlay_panel_style(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(theme.palette().background.base.color)),
        border: Border {
            color: theme.palette().background.base.text,
            width: 0.25,
            radius: Radius::new(15.0),
        },
        ..Default::default()
    }
}

/// Returns a UTF-8 preview style with black text on white.
pub fn text_preview_style(theme: &Theme) -> container::Style {
    container::Style {
        text_color: Some(FyndyrColor::BLACK),
        background: Some(Background::Color(FyndyrColor::WHITE)),
        border: Border {
            color: if theme.palette().is_dark {
                FyndyrColor::WHITE
            } else {
                FyndyrColor::BLACK
            },
            width: 0.25,
            radius: Radius::new(0.0),
        },
        ..Default::default()
    }
}

pub fn column_view_scrollbar(theme: &Theme, _status: scrollable::Status) -> scrollable::Style {
    let rail_bg = theme.palette().background.weak.color;
    let scroller_bg = Background::Color(theme.palette().secondary.weak.color);

    scrollable::Style {
        container: container::Style {
            ..Default::default()
        },
        vertical_rail: scrollable::Rail {
            background: Some(Background::Color(rail_bg)),
            border: Border {
                radius: Radius::new(15.0),
                ..Default::default()
            },
            scroller: scrollable::Scroller {
                background: scroller_bg,
                border: Border {
                    radius: Radius::new(15.0),
                    ..Default::default()
                },
            },
        },
        horizontal_rail: scrollable::Rail {
            background: Some(Background::Color(rail_bg)),
            border: Border {
                radius: Radius::new(15.0),
                ..Default::default()
            },
            scroller: scrollable::Scroller {
                background: scroller_bg,
                border: Border {
                    radius: Radius::new(15.0),
                    ..Default::default()
                },
            },
        },
        gap: None,

        auto_scroll: scrollable::AutoScroll {
            background: Background::Color(theme.palette().background.base.color.scale_alpha(0.9)),
            border: Border {
                color: theme.palette().background.base.text.scale_alpha(0.8),
                width: 1.0,
                radius: Radius::new(15.0),
            },
            shadow: Shadow::default(),
            icon: theme.palette().background.base.text.scale_alpha(0.8),
        },
    }
}

pub fn search_field_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    // Rounded field with an accent focus ring, like Finder
    let border = match status {
        text_input::Status::Focused { .. } => Border {
            radius: 20.0.into(),
            width: 3.0,
            color: fyndyr_accent(theme).base.color,
        },
        text_input::Status::Hovered => Border {
            radius: 20.0.into(),
            width: 0.5,
            color: theme.palette().background.weak.text,
        },
        _ => Border {
            radius: 20.0.into(),
            width: 0.25,
            color: theme.palette().background.base.text,
        },
    };

    text_input::Style {
        background: Background::Color(theme.palette().background.weak.color),
        placeholder: theme.palette().background.base.text,
        value: theme.palette().background.base.text,
        selection: theme.palette().background.strong.color,
        border,
    }
}

const RENAME_SELECTION_ALPHA: f32 = 0.35;

/// Returns the inline rename field style: the list background with a thin accent ring,
/// so it reads as a field inside the blue selection, like Finder and Explorer.
pub fn rename_field_style(theme: &Theme, _status: text_input::Status) -> text_input::Style {
    let surfaces = Surfaces::of(theme);
    text_input::Style {
        background: Background::Color(surfaces.list),
        border: Border {
            color: surfaces.accent,
            width: 1.0,
            radius: Radius::new(3.0),
        },
        placeholder: surfaces.secondary_text,
        value: surfaces.text,
        selection: surfaces.accent.scale_alpha(RENAME_SELECTION_ALPHA),
    }
}

/// Returns Finder-style search scope button styles: the selected one is a lighter pill with brighter text.
pub fn scope_button_style(theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let hovered = status == button::Status::Hovered;
    let surfaces = Surfaces::of(theme);
    button::Style {
        background: selected.then(|| Background::Color(theme.palette().background.strong.color)),
        text_color: if selected || hovered {
            surfaces.emphasis
        } else {
            surfaces.secondary_text
        },
        border: Border {
            radius: Radius::new(6.0),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Returns the sidebar background style.
pub fn sidebar_background_style(theme: &Theme) -> container::Style {
    surface_style(Surfaces::of(theme).sidebar)
}

/// Returns the toolbar and column heading background style.
pub fn toolbar_background_style(theme: &Theme) -> container::Style {
    surface_style(Surfaces::of(theme).toolbar)
}

/// Returns the file list background style.
pub fn list_background_style(theme: &Theme) -> container::Style {
    surface_style(Surfaces::of(theme).list)
}

fn surface_style(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..Default::default()
    }
}

/// Returns the style for the line under the column headings.
pub fn heading_separator_style(theme: &Theme) -> rule::Style {
    heading_rule_style(Surfaces::of(theme).separator)
}

/// Returns the style for dividers between column headings.
pub fn column_divider_style(theme: &Theme) -> rule::Style {
    heading_rule_style(Surfaces::of(theme).column_divider)
}

fn heading_rule_style(color: Color) -> rule::Style {
    rule::Style {
        color,
        radius: Radius::new(0.0),
        fill_mode: rule::FillMode::Full,
        snap: true,
    }
}

/// Returns the style for toasts, progress panels and dialogs, with a soft shadow.
pub fn popup_style(theme: &Theme) -> container::Style {
    let surfaces = Surfaces::of(theme);
    container::Style {
        text_color: Some(surfaces.text),
        background: Some(Background::Color(surfaces.popup)),
        border: Border {
            color: surfaces.popup_border,
            width: 1.0,
            radius: Radius::new(10.0),
        },
        shadow: popup_shadow(),
        ..Default::default()
    }
}

const POPUP_SHADOW_ALPHA: f32 = 0.35;

/// Returns the soft shadow under anything floating above the window.
fn popup_shadow() -> Shadow {
    Shadow {
        color: Color::BLACK.scale_alpha(POPUP_SHADOW_ALPHA),
        offset: Vector::new(0.0, 4.0),
        blur_radius: 12.0,
    }
}

/// Returns the style that dims the window behind a dialog or menu.
pub fn backdrop_style(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Surfaces::of(theme).backdrop)),
        border: Border {
            color: theme.palette().background.base.text,
            width: 0.25,
            radius: Radius::new(15.0),
        },
        ..Default::default()
    }
}

/// Returns the style for the "×" that dismisses a toast or cancels a job.
pub fn popup_close_button_style(theme: &Theme, status: button::Status) -> button::Style {
    let surfaces = Surfaces::of(theme);
    button::Style {
        background: None,
        text_color: match status {
            button::Status::Hovered | button::Status::Pressed => surfaces.text,
            _ => surfaces.secondary_text,
        },
        ..Default::default()
    }
}

pub fn job_progress_style(theme: &Theme) -> progress_bar::Style {
    let surfaces = Surfaces::of(theme);
    progress_bar::Style {
        background: Background::Color(surfaces.separator),
        bar: Background::Color(surfaces.accent),
        border: Border {
            radius: Radius::new(3.0),
            ..Default::default()
        },
    }
}

/// Returns the color for dates, sizes and other quieter text.
pub fn secondary_text_style(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(Surfaces::of(theme).secondary_text),
        ..text::Style::default()
    }
}

/// Returns the color for a toolbar caption under a disabled button.
pub fn disabled_caption_style(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(
            Surfaces::of(theme)
                .secondary_text
                .scale_alpha(DISABLED_TEXT_ALPHA),
        ),
        ..text::Style::default()
    }
}

/// Returns the color for section titles in the sidebar and search dropdown.
pub fn section_text_style(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(Surfaces::of(theme).section_text),
        ..text::Style::default()
    }
}

/// Returns the warning mark color: danger for errors and destructive questions, accent otherwise.
pub fn alert_icon_style(theme: &Theme, danger: bool) -> text::Style {
    let surfaces = Surfaces::of(theme);
    text::Style {
        color: Some(if danger {
            surfaces.danger
        } else {
            surfaces.accent
        }),
        ..text::Style::default()
    }
}

/// What a sidebar item is showing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidebarItemState {
    /// The highlight behind the selected location.
    pub selected: bool,
    pub hovered: bool,
    /// Dragged items would be dropped into it.
    pub drop_target: bool,
}

/// Returns a sidebar location's style: the selected-file pill, Fyndyr blue when focused, graphite otherwise.
pub fn sidebar_item_style(
    theme: &Theme,
    state: SidebarItemState,
    focused: bool,
) -> container::Style {
    let surfaces = Surfaces::of(theme);
    let (selection, selection_text) = selection_colors(theme, focused);
    let text_color = if state.selected {
        selection_text
    } else if state.hovered {
        surfaces.emphasis
    } else {
        surfaces.text
    };
    let background = if state.drop_target {
        Some(surfaces.drop_target)
    } else if state.selected {
        Some(selection)
    } else {
        None
    };
    container::Style {
        text_color: Some(text_color),
        background: background.map(Background::Color),
        border: Border {
            radius: Radius::new(8.0),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Returns a sidebar glyph's color: accent until selected, then the pill's text color.
pub fn sidebar_icon_color(theme: &Theme, selected: bool, focused: bool) -> Color {
    if selected {
        selection_colors(theme, focused).1
    } else {
        fyndyr_accent(theme).base.color
    }
}

/// What an icon view tile is showing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TileState {
    pub selected: bool,
    pub hovered: bool,
    /// Dragged items would be dropped into it.
    pub drop_target: bool,
    /// A hidden or read-only file.
    pub dimmed: bool,
}

/// Returns an icon view tile's style: accent behind a selected one, outlined when selected or hovered.
pub fn icon_tile_style(theme: &Theme, state: TileState, focused: bool) -> container::Style {
    let surfaces = Surfaces::of(theme);
    let (selection, selection_text) = selection_colors(theme, focused);
    let text_color = if state.selected {
        selection_text
    } else if state.hovered {
        surfaces.emphasis
    } else if state.dimmed {
        surfaces.section_text
    } else {
        surfaces.text
    };
    let background = if state.selected {
        selection
    } else if state.drop_target {
        surfaces.drop_target
    } else if state.hovered {
        theme.palette().background.weak.color
    } else {
        surfaces.list
    };
    container::Style {
        text_color: Some(text_color),
        background: Some(Background::Color(background)),
        border: Border {
            color: surfaces.accent,
            width: if state.selected || state.hovered {
                1.0
            } else {
                0.0
            },
            radius: Radius::new(10.0),
        },
        ..Default::default()
    }
}

/// Returns the style for the name under an icon view tile.
pub fn icon_label_style(theme: &Theme, state: TileState, focused: bool) -> container::Style {
    container::Style {
        border: Border {
            width: 1.0,
            radius: Radius::new(10.0),
            ..Default::default()
        },
        ..icon_tile_style(theme, state, focused)
    }
}

/// Returns a path bar step's style, highlighted while dragged items would drop into it.
pub fn path_step_style(theme: &Theme, drop_target: bool) -> container::Style {
    container::Style {
        background: drop_target.then(|| Background::Color(Surfaces::of(theme).drop_target)),
        border: Border {
            radius: Radius::new(4.0),
            ..Default::default()
        },
        ..Default::default()
    }
}
