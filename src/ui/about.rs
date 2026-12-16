//! The About Fyndyr window: a compact Finder-style panel with the app icon, version and copyright.

use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::ui::colors::FyndyrColor;
use crate::ui::fonts::{semibold_text_font, text_font};
use crate::ui::icons::Icon;
use crate::ui::shared::modal::{center_about_modal, ABOUT_DIALOG_HEIGHT, ABOUT_DIALOG_WIDTH};
use crate::ui::surfaces::Surfaces;
use iced::alignment::Horizontal;
use iced::border;
use iced::widget::{column, container, mouse_area, row, stack, text, Space};
use iced::{Color, Element, Length, Padding, Theme, Widget};

/// The line under the name, like Finder's "The Macintosh Desktop Experience".
pub const TAGLINE: &str = "The Mach Studio Experience for Linux";

pub const COPYRIGHT: &str = "© 2026 Mach Studio";

pub const LICENSE: &str = "MIT License";

const ICON_SIZE: f32 = 128.0;
const NAME_SIZE: f32 = 15.0;
const TAGLINE_SIZE: f32 = 17.0;
const VERSION_SIZE: f32 = 11.0;
const FOOTER_SIZE: f32 = 10.0;
const LIGHT_SIZE: f32 = 12.0;
const LIGHT_GAP: f32 = 8.0;

/// Returns "Fyndyr version 0.1.0", with the short commit in parentheses if recorded at build time.
pub fn version_line(version: &str, commit: Option<&str>) -> String {
    match commit.map(str::trim).filter(|commit| !commit.is_empty()) {
        Some(commit) => format!("Fyndyr version {version} ({commit})"),
        None => format!("Fyndyr version {version}"),
    }
}

/// Returns this build's version line.
pub fn version_text() -> String {
    version_line(env!("CARGO_PKG_VERSION"), option_env!("FYNDYR_GIT_COMMIT"))
}

/// Returns the About window, centered over a dimmed backdrop that swallows clicks; only Escape, Cmd/Ctrl+. and the close button dismiss it.
pub fn about_overlay<'a>(model: &'a Fyndyr) -> Element<'a, Message> {
    center_about_modal(about_panel(model))
}

/// Returns the panel itself, so tests and previews can draw it alone.
pub fn about_panel(model: &Fyndyr) -> Element<'static, Message> {
    let title_font = semibold_text_font(model);
    let body_font = text_font(model);
    let surfaces = Surfaces::of(&model.settings.theme());
    let idle = idle_light(&model.settings.theme());

    let icon = container(Icon::App.view(ICON_SIZE, ICON_SIZE)).boxed();

    let content = column![
        icon,
        Space::new().height(18.0),
        text("Fyndyr")
            .font(title_font)
            .size(NAME_SIZE)
            .align_x(Horizontal::Center),
        text(TAGLINE)
            .font(body_font)
            .size(TAGLINE_SIZE)
            .color(surfaces.secondary_text)
            .align_x(Horizontal::Center)
            .width(Length::Fill),
        text(version_text())
            .font(body_font)
            .size(VERSION_SIZE)
            .color(surfaces.secondary_text)
            .align_x(Horizontal::Center)
            .width(Length::Fill),
        Space::new().height(28.0),
        text(COPYRIGHT)
            .font(body_font)
            .size(FOOTER_SIZE)
            .color(surfaces.secondary_text)
            .align_x(Horizontal::Center)
            .width(Length::Fill),
        text(LICENSE)
            .font(body_font)
            .size(FOOTER_SIZE)
            .color(surfaces.secondary_text)
            .align_x(Horizontal::Center)
            .width(Length::Fill),
    ]
    .spacing(4)
    .align_x(Horizontal::Center)
    .width(Length::Fill);

    // Traffic lights sit top-left over the content; only the close button does anything
    let lights = row![
        traffic_light(FyndyrColor::RED, Some(Message::CloseAbout)),
        traffic_light(idle, None),
        traffic_light(idle, None),
    ]
    .spacing(LIGHT_GAP);

    stack![
        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding::new(28.0).top(36.0))
            .align_x(Horizontal::Center)
            .center_y(Length::Fill),
        container(lights)
            .padding(Padding::ZERO.top(12.0).left(14.0))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_left(Length::Fill)
            .align_top(Length::Fill),
    ]
    .width(ABOUT_DIALOG_WIDTH)
    .height(ABOUT_DIALOG_HEIGHT)
    .boxed()
}

/// Returns a window-button circle. `on_press` is only set on the close button.
fn traffic_light(color: Color, on_press: Option<Message>) -> Element<'static, Message> {
    let dot = container(Space::new())
        .width(LIGHT_SIZE)
        .height(LIGHT_SIZE)
        .style(move |_| container::Style {
            background: Some(color.into()),
            border: border::rounded(LIGHT_SIZE / 2.0),
            ..Default::default()
        });
    match on_press {
        Some(message) => mouse_area(dot)
            .on_press(message)
            .interaction(iced::mouse::Interaction::Pointer)
            .boxed(),
        None => dot.boxed(),
    }
}

/// Returns a quiet gray for the unused minimize and zoom buttons.
fn idle_light(theme: &Theme) -> Color {
    if theme.palette().is_dark {
        Color::from_rgb8(0x5c, 0x5c, 0x60)
    } else {
        Color::from_rgb8(0xd8, 0xd8, 0xdc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_without_a_commit_shows_only_the_version() {
        assert_eq!(version_line("0.1.0", None), "Fyndyr version 0.1.0");
        assert_eq!(version_line("0.1.0", Some("")), "Fyndyr version 0.1.0");
        assert_eq!(version_line("0.1.0", Some("  ")), "Fyndyr version 0.1.0");
    }

    #[test]
    fn a_build_with_a_commit_puts_it_in_parentheses() {
        assert_eq!(
            version_line("0.1.0", Some("d95fea1")),
            "Fyndyr version 0.1.0 (d95fea1)"
        );
        assert_eq!(
            version_line("0.1.0", Some(" d95fea1\n")),
            "Fyndyr version 0.1.0 (d95fea1)"
        );
    }
}
