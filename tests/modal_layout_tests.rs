//! Placement math for centered dialogs and context menus: they stay inside the window,
//! and short windows keep titles and buttons in view.
use fyndyr::ui::context_menu::overlay::place_context_menu;
use fyndyr::ui::shared::modal::{
    clamp_submenu_offset, clamp_to_bounds, modal_panel_size, pinned_heights, MODAL_MARGIN,
};
use iced::{Point, Size};

#[test]
fn a_wide_window_gives_the_dialog_its_preferred_width() {
    let size = modal_panel_size(512.0, Size::new(1440.0, 900.0), MODAL_MARGIN);
    assert_eq!(size.width, 512.0);
    assert_eq!(size.height, 900.0 - 2.0 * MODAL_MARGIN);
}

#[test]
fn a_narrow_or_short_window_caps_the_dialog_to_the_bounds_minus_the_margin() {
    let size = modal_panel_size(512.0, Size::new(400.0, 200.0), MODAL_MARGIN);
    assert_eq!(
        size,
        Size::new(400.0 - 2.0 * MODAL_MARGIN, 200.0 - 2.0 * MODAL_MARGIN)
    );
}

#[test]
fn the_dialog_body_shrinks_so_the_title_and_buttons_stay_reachable() {
    let heights = pinned_heights(48.0, 800.0, Some(36.0), 16.0, 200.0);
    assert_eq!(heights.header, 48.0);
    assert_eq!(heights.footer, 36.0);
    // max height - header - footer - spacings
    assert_eq!(heights.body, 84.0);
    assert_eq!(heights.total, 200.0);
}

#[test]
fn a_menu_near_the_bottom_shifts_up_to_the_window_edge() {
    let placed = place_context_menu(
        Point::new(20.0, 480.0),
        Size::new(270.0, 150.0),
        None,
        Size::new(640.0, 540.0),
    );
    assert_eq!(placed.origin, Point::new(20.0, 390.0));
    assert_eq!(placed.menu_viewport, 150.0);
}

#[test]
fn a_menu_near_the_right_shifts_left_to_the_window_edge() {
    let placed = place_context_menu(
        Point::new(500.0, 40.0),
        Size::new(270.0, 150.0),
        None,
        Size::new(640.0, 540.0),
    );
    assert_eq!(placed.origin, Point::new(370.0, 40.0));
}

#[test]
fn a_menu_taller_than_the_window_pins_to_the_top_and_scrolls() {
    let placed = place_context_menu(
        Point::new(20.0, 80.0),
        Size::new(270.0, 800.0),
        None,
        Size::new(640.0, 540.0),
    );
    assert_eq!(placed.origin, Point::new(20.0, 0.0));
    assert_eq!(placed.menu_viewport, 540.0);
}

#[test]
fn a_submenu_flips_to_the_left_when_it_will_not_fit_on_the_right() {
    let menu = Size::new(270.0, 200.0);
    let submenu = Size::new(220.0, 120.0);
    let placed = place_context_menu(
        Point::new(400.0, 40.0),
        menu,
        Some((24.0, submenu)),
        Size::new(640.0, 540.0),
    );
    assert!(!placed.submenu_on_right);

    assert_eq!(placed.origin, Point::new(150.0, 40.0));
}

#[test]
fn a_submenu_that_hangs_below_the_menu_shifts_the_group_up() {
    let placed = place_context_menu(
        Point::new(20.0, 400.0),
        Size::new(270.0, 100.0),
        Some((80.0, Size::new(220.0, 200.0))),
        Size::new(640.0, 540.0),
    );

    assert_eq!(placed.origin.y, 260.0);
    assert_eq!(placed.submenu_offset, 80.0);
}

#[test]
fn a_submenu_offset_is_clamped_when_the_window_is_too_short() {
    assert_eq!(clamp_submenu_offset(400.0, 200.0, 0.0, 540.0), 340.0);
}

#[test]
fn clamp_leaves_a_menu_that_already_fits_where_it_is() {
    let pos = clamp_to_bounds(
        Point::new(20.0, 30.0),
        Size::new(200.0, 100.0),
        Size::new(640.0, 400.0),
    );
    assert_eq!(pos, Point::new(20.0, 30.0));
}
