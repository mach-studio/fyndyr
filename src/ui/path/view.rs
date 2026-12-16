use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::ui::navigation::content::navigation_content;
use crate::ui::path::column::content::{column_content, column_search_results};
use crate::ui::path::icon::content::{icon_content, icon_search_results};
use crate::ui::path::list::content::{list_content, search_results_content};
use crate::ui::path::path_type::PathType;
use crate::ui::search::bar::search_bar;
use iced::alignment::Horizontal;
use iced::widget::{column, container};
use iced::{Element, Length, Widget};

pub fn path_view(model: &Fyndyr) -> Element<'_, Message> {
    let mut content = column![].spacing(4).align_x(Horizontal::Center);

    content = content.push(navigation_content(model));

    content = content.push(folder_contents(model));

    container(content)
        .align_top(Length::Fill)
        .center_x(Length::Fill)
        .boxed()
}

/// Favorites and Trash share the same folder/search renderers in every view.
pub fn folder_contents(model: &Fyndyr) -> Element<'_, Message> {
    if model.search.is_active() {
        let results = match model.path_type {
            PathType::List => search_results_content(model),
            PathType::Icon => icon_search_results(model),
            PathType::Column => column_search_results(model),
        };
        column![search_bar(model), results].spacing(4).boxed()
    } else {
        match model.path_type {
            PathType::List => list_content(model),
            PathType::Icon => icon_content(model),
            PathType::Column => column_content(model),
        }
    }
}
