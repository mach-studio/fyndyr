use crate::app::message::{InfoMessage, Message};
use crate::app::model::Fyndyr;
use crate::ui::fonts::{semibold_text_font, ICON_FONT};
use crate::ui::icons::EXIT_ICON;
use crate::ui::styles::{popup_close_button_style, search_exit_button_style};
use iced::alignment::Vertical;
use iced::widget::{button, container, row, text, tooltip};
use iced::{Element, Length, Padding, Widget};
use std::ffi::OsString;
use std::time::Duration;

/// Environment variable set by Hyprland in every program it starts.
pub const HYPRLAND_SIGNATURE_VAR: &str = "HYPRLAND_INSTANCE_SIGNATURE";

/// Id of the sidebar close button's container, for tests.
pub const WINDOW_CLOSE_BUTTON_ID: &str = "window_close_button";

/// Returns whether the sidebar shows a close button: only under Hyprland, which draws no title bar.
/// `var` reads an environment variable, so tests can avoid changing the process environment.
pub fn shows_window_controls(var: impl Fn(&str) -> Option<OsString>) -> bool {
    cfg!(target_os = "linux") && var(HYPRLAND_SIGNATURE_VAR).is_some_and(|value| !value.is_empty())
}

/// Returns the window's close button at the top of the sidebar (see `shows_window_controls`).
/// Quits like the frame's close button and Cmd/Ctrl+Q, asking first while files are copied.
/// In a narrow sidebar it is clipped rather than widening the sidebar.
pub fn window_close_button(model: &Fyndyr) -> Option<Element<'static, Message>> {
    if !model.show_window_controls {
        return None;
    }
    let close = button(text(EXIT_ICON).font(ICON_FONT).size(18))
        .on_press(Message::ExitProgram)
        .padding(Padding::new(0.0))
        .style(popup_close_button_style);

    let close = tooltip(close, text("Click to close Fyndyr").size(12))
        .position(tooltip::Position::Right)
        .delay(Duration::from_millis(500))
        .gap(10)
        .boxed();

    Some(
        container(close)
            .id(WINDOW_CLOSE_BUTTON_ID)
            .padding(Padding::new(10.0))
            .width(Length::Fill)
            .clip(true)
            .boxed(),
    )
}

/// Returns the close control for an info panel.
pub fn info_window_buttons<'a>(heading: String, model: &'a Fyndyr) -> Element<'a, Message> {
    row![
        button(text(EXIT_ICON).font(ICON_FONT).size(18))
            .on_press(Message::Info(InfoMessage::Close))
            .padding(Padding::new(0.0))
            .style(search_exit_button_style),
        text(heading).font(semibold_text_font(model)).size(14),
    ]
    .spacing(8)
    .padding(Padding::new(0.0))
    .align_y(Vertical::Center)
    .boxed()
}
