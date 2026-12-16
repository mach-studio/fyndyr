use crate::app::message::{Message, SearchMessage};
use crate::app::model::Fyndyr;
use crate::services::search::query::{SearchMode, SearchScope};
use crate::ui::fonts::semibold_text_font;
use crate::ui::search::spinner::{spinner, SPINNER_SIZE};
use crate::ui::search::state::REMOTE_CONTENTS_REASON;
use crate::ui::styles::scope_button_style;
use crate::ui::surfaces::Surfaces;
use iced::alignment::Vertical;
use iced::widget::{button, container, row, text, tooltip, Space};
use iced::{Element, Length, Padding, Widget};
use std::path::Path;

pub const THIS_COMPUTER: &str = "This Computer";

/// Left edge of the line, aligned with the Back / Forward buttons.
const SEARCH_BAR_LEFT: f32 = 20.0;

const SPINNER_GAP: f32 = 6.0;

/// Returns the search scope line under the Back / Forward buttons, e.g. `Search: arch-station kenny`.
/// The scope in use is highlighted; clicking the other switches to it. Contents is also toggled here.
/// While searching, a spinner sits at the end; afterwards an empty slot of the same size keeps the height.
pub fn search_bar(model: &Fyndyr) -> Element<'_, Message> {
    let surfaces = Surfaces::of(&model.settings.theme());

    // Trash never offers a whole-computer scope
    if model.is_trash_location() {
        return row![
            text("Search:").size(13).color(surfaces.secondary_text),
            text("Trash").font(semibold_text_font(model)).size(13),
            contents_control(model),
            search_activity(model.search.is_running(), surfaces.accent),
        ]
        .align_y(Vertical::Center)
        .spacing(8)
        .width(Length::Fill)
        .padding(Padding::new(0.0).left(SEARCH_BAR_LEFT))
        .boxed();
    }

    let computer = model
        .active_host()
        .map(|h| h.name.clone())
        .unwrap_or_else(|| THIS_COMPUTER.to_string());

    row![
        text("Search:").size(13).color(surfaces.secondary_text),
        scope_button(computer, SearchScope::Computer, model),
        scope_button(
            folder_scope_label(&model.active_entry.path),
            SearchScope::Folder,
            model
        ),
        contents_control(model),
        search_activity(model.search.is_running(), surfaces.accent),
    ]
    .align_y(Vertical::Center)
    .spacing(2)
    .width(Length::Fill)
    .padding(Padding::new(0.0).left(SEARCH_BAR_LEFT))
    .boxed()
}

/// Returns the spinner while searching, otherwise an empty slot of the same size.
fn search_activity<'a>(running: bool, accent: iced::Color) -> Element<'a, Message> {
    let activity = if running {
        spinner(accent)
    } else {
        Space::new()
            .width(SPINNER_SIZE)
            .height(SPINNER_SIZE)
            .boxed()
    };

    container(activity)
        .padding(Padding::new(0.0).left(SPINNER_GAP))
        .boxed()
}

/// Returns a scope name's style: a lighter rounded background when selected, otherwise grey text.
fn scope_button(label: String, scope: SearchScope, model: &Fyndyr) -> Element<'_, Message> {
    let selected = model.search.scope == scope;

    button(text(label).font(semibold_text_font(model)).size(13))
        .on_press(Message::Search(SearchMessage::ScopeChanged { scope }))
        .padding(Padding::new(2.0).left(8.0).right(8.0))
        .style(move |theme: &iced::Theme, status| scope_button_style(theme, status, selected))
        .boxed()
}

/// Returns the Contents toggle. Disabled on remote hosts, where contents search would download every file.
fn contents_control(model: &Fyndyr) -> Element<'_, Message> {
    let available = model.file_system.is_local();
    let selected = available && model.search.contents_opt_in;
    let label = text("Contents").font(semibold_text_font(model)).size(13);
    let control = button(label)
        .padding(Padding::new(2.0).left(8.0).right(8.0))
        .style(move |theme: &iced::Theme, status| scope_button_style(theme, status, selected));
    if !available {
        return tooltip(control, text(REMOTE_CONTENTS_REASON).size(12))
            .position(tooltip::Position::Bottom)
            .boxed();
    }
    let mode = if selected {
        SearchMode::Name
    } else {
        SearchMode::Contents
    };
    control
        .on_press(Message::Search(SearchMessage::Choose { mode }))
        .boxed()
}

/// Returns the current-folder scope name, e.g. `Documents`. `/` is shown as is.
pub fn folder_scope_label(folder: &Path) -> String {
    folder
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| folder.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_label_uses_the_folder_name() {
        assert_eq!(folder_scope_label(Path::new("/home/kenny")), "kenny");
        assert_eq!(folder_scope_label(Path::new("/")), "/");
    }
}
