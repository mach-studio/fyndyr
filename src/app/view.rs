use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::services::rename_state::RENAME_FIELD_ID;
use crate::ui::about::about_overlay;
use crate::ui::confirm_dialog::view::confirm_dialog_overlay;
use crate::ui::context_menu::overlay::context_menu_overlay;
use crate::ui::drag_and_drop::overlay::drag_overlay;
use crate::ui::favorite::info_overlay::favorite_info_overlay;
use crate::ui::footer::view::footer_view;
use crate::ui::host::drive_info_overlay::drive_info_overlay;
use crate::ui::host::erase_sheet::erase_sheet_overlay;
use crate::ui::host::first_aid_sheet::first_aid_sheet_overlay;
use crate::ui::host::info_overlay::host_info_overlay;
use crate::ui::host::view::host_view;
use crate::ui::info::overlay::InfoOverlay;
use crate::ui::network::info_overlay::network_info_overlay;
use crate::ui::network::login_dialog_overlay::login_dialog_overlay;
use crate::ui::network::view::network_view;
use crate::ui::path::info_overlay::path_info_overlay;
use crate::ui::path::view::path_view;
use crate::ui::shared::click_away::click_away;
use crate::ui::shared::layers::{layered, no_layer};
use crate::ui::sidebar::selection::SidebarSelection;
use crate::ui::sidebar::view::sidebar_view;
use crate::ui::styles::{sidebar_background_style, toolbar_background_style};
use crate::ui::toast::view::notices_overlay;
use crate::ui::trash::info_overlay::trash_info_overlay;
use crate::ui::trash::view::trash_view;
use iced::widget::{column, container, row};
use iced::{Length, Padding, Widget};

/// Builds the whole UI: the sidebar and the main content area.
pub fn view<'a>(model: &'a Fyndyr) -> impl Widget<Message> + 'a {
    let main_content = column![match model.selected_sidebar {
        SidebarSelection::Favorite(..) => path_view(model).boxed(),
        SidebarSelection::Host | SidebarSelection::RemoteHost(..) => host_view(model).boxed(),
        SidebarSelection::Network => network_view(model).boxed(),
        SidebarSelection::Trash => trash_view(model).boxed(),
    }]
    .height(Length::Fill)
    .padding(Padding::ZERO.top(10.0));

    let main_content = column![main_content, footer_view(model)];
    let main_content = container(main_content).style(toolbar_background_style);

    let content = if model.sidebar_width.is_hidden() {
        row![main_content].boxed()
    } else {
        let sidebar_content = container(sidebar_view(model))
            .height(Length::Fill)
            .style(sidebar_background_style);
        row![sidebar_content, main_content].boxed()
    };

    // Bottom to top. Every layer is always passed so each keeps its slot (see `layered`),
    // which keeps the content's scroll position whatever is showing.
    let view_content = layered(
        content,
        [
            if model.context_menu_state.is_some() {
                context_menu_overlay(model)
            } else {
                no_layer()
            },
            match &model.info_overlay {
                Some(InfoOverlay::Favorite(_)) => favorite_info_overlay(model),
                Some(InfoOverlay::Host(_)) => host_info_overlay(model),
                Some(InfoOverlay::Drive(_)) => drive_info_overlay(model),
                Some(InfoOverlay::Network(_)) => network_info_overlay(model),
                Some(InfoOverlay::Trash(_)) => trash_info_overlay(model),
                Some(InfoOverlay::Path(_)) => path_info_overlay(model),
                None => no_layer(),
            },
            model
                .login_dialog_state
                .as_ref()
                .map_or_else(no_layer, |dialog| login_dialog_overlay(model, dialog)),
            model
                .erase_sheet
                .as_ref()
                .map_or_else(no_layer, |sheet| erase_sheet_overlay(sheet, model)),
            model
                .first_aid_sheet
                .as_ref()
                .map_or_else(no_layer, |sheet| first_aid_sheet_overlay(sheet, model)),
            if model.about_open {
                about_overlay(model)
            } else {
                no_layer()
            },
            notices_overlay(model),
            model
                .confirm_dialog
                .as_ref()
                .map_or_else(no_layer, |dialog| confirm_dialog_overlay(dialog, model)),
            drag_overlay(model),
            crate::ui::shutdown::shutdown_overlay(model),
        ],
    );

    // While renaming, a click outside the name field commits the rename before the click is handled
    click_away(
        view_content,
        RENAME_FIELD_ID,
        model
            .rename_state
            .is_some()
            .then_some(Message::CommitRename),
    )
}
