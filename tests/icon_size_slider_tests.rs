use fyndyr::app::message::*;
use fyndyr::app::model::*;
use fyndyr::app::update::*;
use fyndyr::file_systems::entry::*;
use fyndyr::services::sort::state::*;
use fyndyr::ui::context_menu::background::*;
use fyndyr::ui::context_menu::item::*;
use fyndyr::ui::footer::view::*;
use fyndyr::ui::path::icon::size::*;
use fyndyr::ui::path::path_type::*;
use fyndyr::ui::sidebar::selection::*;

fn icon_view() -> Fyndyr {
    Fyndyr {
        path_type: PathType::Icon,
        selected_sidebar: SidebarSelection::Favorite(0),
        ..Default::default()
    }
}

#[test]
fn test_background_menu_no_longer_offers_icon_size() {
    let menu = background_context_menu(&FileSystemEntry::default(), &SortState::default(), false);
    assert!(!menu.iter().any(|item| matches!(
        item,
        ContextMenuItem::SubMenu { label, .. } if label == "Icon Size"
    )));
}

#[test]
fn test_slider_has_one_stop_per_size_smallest_first() {
    let steps: Vec<u8> = IconSize::ALL.iter().map(|s| s.step()).collect();
    assert_eq!(steps, [0, 1, 2, 3, 4]);
    for size in IconSize::ALL {
        assert_eq!(IconSize::from_step(size.step()), size);
    }
    assert_eq!(IconSize::default().step(), 2);

    assert_eq!(IconSize::from_step(9), IconSize::ExtraLarge);
}

#[test]
fn test_slider_shows_only_in_icon_view_of_a_folder_or_the_trash() {
    let mut model = icon_view();
    assert!(shows_icon_size_slider(&model));
    model.selected_sidebar = SidebarSelection::Trash;
    assert!(shows_icon_size_slider(&model));

    for path_type in [PathType::List, PathType::Column] {
        model.path_type = path_type;
        assert!(!shows_icon_size_slider(&model), "{path_type:?}");
    }

    model.path_type = PathType::Icon;
    for selection in [SidebarSelection::Network, SidebarSelection::Host] {
        model.selected_sidebar = selection;
        assert!(!shows_icon_size_slider(&model));
    }
}

#[test]
fn test_moving_the_slider_resizes_the_icons() {
    let mut model = icon_view();
    let _ = update(
        &mut model,
        Message::SetIconSize {
            size: IconSize::from_step(4),
        },
    );
    assert_eq!(model.icon_size, IconSize::ExtraLarge);
    assert_eq!(model.icon_size.step(), 4);
}

#[test]
fn test_ctrl_plus_and_minus_move_the_slider() {
    let mut model = icon_view();
    let _ = update(&mut model, Message::StepIconSize { bigger: true });
    assert_eq!(model.icon_size.step(), 3);
    let _ = update(&mut model, Message::StepIconSize { bigger: false });
    let _ = update(&mut model, Message::StepIconSize { bigger: false });
    assert_eq!(model.icon_size.step(), 1);
}
