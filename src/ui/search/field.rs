use crate::app::message::{Message, SearchMessage};
use crate::app::model::Fyndyr;
use crate::ui::fonts::ICON_FONT;
use crate::ui::icons::{EXIT_ICON, SEARCH_ICON};
use crate::ui::styles::{search_exit_button_style, search_field_style};
use iced::alignment::Vertical;
use iced::widget::{button, container, row, stack, text, text_input, Space};
use iced::{Element, Length, Padding, Widget};

pub fn search_field_width(model: &Fyndyr) -> f32 {
    crate::ui::navigation::layout::for_model(model).search
}

pub const SEARCH_FIELD_HEIGHT: f32 = 30.0;

/// Returns the Finder-like search field: magnifier on the left, clear button on the right once something is typed.
pub fn search_field(model: &Fyndyr) -> Element<'_, Message> {
    let input = text_input("Search", &model.search.text)
        .id(model.search.input_id.clone())
        .on_input(|text| Message::Search(SearchMessage::Changed { search_text: text }))
        .width(Length::Fill)
        .padding(Padding::new(6.0).left(30.0).right(28.0))
        .size(13)
        .style(search_field_style);

    let magnifier = text(SEARCH_ICON)
        .font(ICON_FONT)
        .size(13)
        .color(model.settings.theme().palette().background.weak.text);

    let mut decorations = row![magnifier, Space::new().width(Length::Fill)];
    if !model.search.text.is_empty() {
        decorations = decorations.push(
            button(text(EXIT_ICON).font(ICON_FONT).size(14))
                .on_press(Message::Search(SearchMessage::Clear))
                .padding(Padding::new(0.0))
                .style(search_exit_button_style)
                .boxed(),
        );
    }

    let decorations = decorations
        .align_y(Vertical::Center)
        .padding(Padding::new(0.0).left(11.0).right(9.0))
        .height(Length::Fill);

    container(stack![input, decorations])
        .width(search_field_width(model))
        .height(SEARCH_FIELD_HEIGHT)
        .align_y(Vertical::Center)
        .boxed()
}
