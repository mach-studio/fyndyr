//! Centered modal dialogs that fit the layout bounds they are given.
//!
//! Position and size come from those bounds, not a cached window size. The body scrolls when too tall;
//! the header and footer stay pinned.
use crate::app::message::Message;
use crate::ui::shared::opaque::opaque;
use iced::advanced::layout;
use iced::advanced::mouse;
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::tree::Tree;
use iced::advanced::widget::{Operation, Widget as CoreWidget};
use iced::advanced::{Layout, Shell};
use iced::widget::{center, container, mouse_area, scrollable};
use iced::{Element, Event, Length, Padding, Point, Rectangle, Size, Theme, Vector, Widget};

/// Space left around a modal so it never touches the window edge.
pub const MODAL_MARGIN: f32 = 24.0;

/// Id of a sheet's or info window's panel, so tests can find where it was laid out.
pub const MODAL_PANEL_ID: &str = "modal_panel";

/// Get Info and the other info overlays.
pub const INFO_DIALOG_WIDTH: f32 = 512.0;
/// SSH login ("Connect to Server").
pub const LOGIN_DIALOG_WIDTH: f32 = 440.0;
/// Disk Utility's Erase sheet.
pub const ERASE_SHEET_WIDTH: f32 = 500.0;
/// Disk Utility's First Aid sheet.
pub const FIRST_AID_SHEET_WIDTH: f32 = 520.0;
/// About Fyndyr, a compact Finder-style panel.
pub const ABOUT_DIALOG_WIDTH: f32 = 330.0;
/// About Fyndyr's fixed height, shrunk only when the window is shorter.
pub const ABOUT_DIALOG_HEIGHT: f32 = 360.0;

/// Returns the size a modal panel may occupy inside `bounds`, leaving `margin` on each side, at most `preferred_width` wide.
pub fn modal_panel_size(preferred_width: f32, bounds: Size, margin: f32) -> Size {
    Size::new(
        preferred_width.min((bounds.width - 2.0 * margin).max(0.0)),
        (bounds.height - 2.0 * margin).max(0.0),
    )
}

/// Heights of the header, scrolling body and footer fitted into `max_height`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PinnedHeights {
    pub header: f32,
    pub body: f32,
    pub footer: f32,
    pub total: f32,
}

/// Fits a header, a body and an optional footer into `max_height`.
///
/// The header and footer keep their heights; the body shrinks and scrolls. `spacing` goes between present parts.
pub fn pinned_heights(
    header: f32,
    body: f32,
    footer: Option<f32>,
    spacing: f32,
    max_height: f32,
) -> PinnedHeights {
    let footer = footer.unwrap_or(0.0);
    let parts = usize::from(header > 0.0) + 1 + usize::from(footer > 0.0);
    let gaps = spacing * parts.saturating_sub(1) as f32;
    let chrome = header + footer + gaps;
    let body = body.min((max_height - chrome).max(0.0));
    PinnedHeights {
        header,
        body,
        footer,
        total: chrome + body,
    }
}

/// Returns a full-window modal layer with the panel centered, at most `preferred_width` wide
/// and the bounds minus [`MODAL_MARGIN`] tall. `body` scrolls if it doesn't fit.
///
/// If `dim` is set, the rest of the window is darkened and ignores clicks. Info overlays leave it
/// visible and only catch clicks on the panel, via `on_panel`.
fn center_modal<'a>(
    mut panel: Element<'a, Message>,
    dim: bool,
    on_panel: Option<Message>,
) -> Element<'a, Message> {
    if let Some(message) = on_panel {
        panel = mouse_area(panel).on_press(message).boxed();
    }

    let stage = center(panel)
        .padding(Padding::new(MODAL_MARGIN))
        .width(Length::Fill)
        .height(Length::Fill);

    if dim {
        opaque(stage.style(crate::ui::styles::backdrop_style)).boxed()
    } else {
        stage.boxed()
    }
}

pub fn info_modal<'a>(
    header: impl Into<Element<'a, Message>>,
    body: impl Into<Element<'a, Message>>,
    on_panel: Message,
) -> Element<'a, Message> {
    let panel = container(pinned_scroll(header, body, None, 10.0))
        .padding(10.0)
        .id(MODAL_PANEL_ID)
        .width(Length::Fill.max(INFO_DIALOG_WIDTH))
        .style(crate::ui::styles::overlay_panel_style)
        .boxed();
    center_modal(panel, false, Some(on_panel))
}

/// Returns the centered About Fyndyr panel over a dimmed backdrop that doesn't dismiss it.
/// Shrinks if the window is smaller than the preferred size plus the margin.
pub fn center_about_modal<'a>(panel: Element<'a, Message>) -> Element<'a, Message> {
    let panel = container(panel)
        .width(ABOUT_DIALOG_WIDTH)
        .height(ABOUT_DIALOG_HEIGHT)
        .style(crate::ui::styles::popup_style)
        .boxed();
    center_modal(panel, true, None)
}

pub fn sheet_modal<'a>(
    header: impl Into<Element<'a, Message>>,
    body: impl Into<Element<'a, Message>>,
    footer: Option<Element<'a, Message>>,
    preferred_width: f32,
) -> Element<'a, Message> {
    let panel = container(pinned_scroll(header, body, footer, 16.0))
        .padding(20.0)
        .id(MODAL_PANEL_ID)
        .width(Length::Fill.max(preferred_width))
        .style(crate::ui::styles::popup_style)
        .boxed();
    center_modal(panel, true, None)
}

fn pinned_scroll<'a>(
    header: impl Into<Element<'a, Message>>,
    body: impl Into<Element<'a, Message>>,
    footer: Option<Element<'a, Message>>,
    spacing: f32,
) -> Element<'a, Message> {
    PinnedScroll {
        header: header.into(),
        body: scrollable(body.into())
            .width(Length::Fill)
            .height(Length::Shrink)
            .boxed(),
        footer,
        spacing,
    }
    ._boxed()
}

/// Returns a column that shrinks to its content but never exceeds its height; the middle scrollable child shrinks.
struct PinnedScroll<'a> {
    header: Element<'a, Message>,
    body: Element<'a, Message>,
    footer: Option<Element<'a, Message>>,
    spacing: f32,
}

impl PinnedScroll<'_> {
    fn child_count(&self) -> usize {
        2 + usize::from(self.footer.is_some())
    }
}

impl iced::advanced::widget::Meta for PinnedScroll<'_> {}

impl CoreWidget<Message, Theme, iced::Renderer> for PinnedScroll<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn diff(&mut self, tree: &mut Tree) {
        if let Some(footer) = &mut self.footer {
            tree.diff_children(&mut [&mut self.header, &mut self.body, footer]);
        } else {
            tree.diff_children(&mut [&mut self.header, &mut self.body]);
        }
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) {
        if tree.children.len() != self.child_count() {
            self.diff(tree);
        }

        let limits = limits.width(Length::Fill).height(Length::Shrink);
        let max = limits.max;
        let child_limits = layout::Limits::new(Size::ZERO, max);

        self.header
            .layout(&mut tree.children[0], renderer, &child_limits);
        let header_h = tree.children[0].size.height;

        let footer_h = if let Some(footer) = self.footer.as_mut() {
            footer.layout(&mut tree.children[2], renderer, &child_limits);
            tree.children[2].size.height
        } else {
            0.0
        };

        let heights = pinned_heights(
            header_h,
            max.height,
            (footer_h > 0.0).then_some(footer_h),
            self.spacing,
            max.height,
        );

        let body_limits = layout::Limits::new(Size::ZERO, Size::new(max.width, heights.body));
        self.body
            .layout(&mut tree.children[1], renderer, &body_limits);
        let body_h = tree.children[1].size.height;

        let heights = pinned_heights(
            header_h,
            body_h,
            (footer_h > 0.0).then_some(footer_h),
            self.spacing,
            max.height,
        );

        let mut y = 0.0;
        tree.children[0].translation = Vector::new(0.0, y);
        y += heights.header;
        if heights.header > 0.0 {
            y += self.spacing;
        }
        tree.children[1].translation = Vector::new(0.0, y);
        y += heights.body;
        if self.footer.is_some() {
            if heights.body > 0.0 || heights.header > 0.0 {
                y += self.spacing;
            }
            tree.children[2].translation = Vector::new(0.0, y);
        }

        tree.size = limits.resolve(
            Length::Fill,
            Length::Shrink,
            Size::new(max.width, heights.total),
        );
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(clipped) = layout.bounds().intersection(viewport) else {
            return;
        };
        for (child, (layout, tree)) in [&self.header, &self.body]
            .into_iter()
            .chain(self.footer.as_ref())
            .zip(layout.iter(&tree.children))
        {
            if layout.bounds().intersects(&clipped) {
                child.draw(tree, renderer, theme, style, layout, cursor, &clipped);
            }
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.container(None, layout.bounds(), viewport);
        operation.traverse(&mut |operation| {
            let mut children = layout.iter_mut(&mut tree.children);
            if let Some((layout, tree)) = children.next() {
                self.header
                    .operate(tree, layout, viewport, renderer, operation);
            }
            if let Some((layout, tree)) = children.next() {
                self.body
                    .operate(tree, layout, viewport, renderer, operation);
            }
            if let (Some(footer), Some((layout, tree))) = (self.footer.as_mut(), children.next()) {
                footer.operate(tree, layout, viewport, renderer, operation);
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let mut children = layout.iter_mut(&mut tree.children);
        if let Some((layout, tree)) = children.next() {
            self.header
                .update(tree, event, layout, cursor, renderer, shell, viewport);
        }
        if let Some((layout, tree)) = children.next() {
            self.body
                .update(tree, event, layout, cursor, renderer, shell, viewport);
        }
        if let (Some(footer), Some((layout, tree))) = (self.footer.as_mut(), children.next()) {
            footer.update(tree, event, layout, cursor, renderer, shell, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        [&self.header, &self.body]
            .into_iter()
            .chain(self.footer.as_ref())
            .zip(layout.iter(&tree.children))
            .map(|(child, (layout, tree))| {
                child.mouse_interaction(tree, layout, cursor, viewport, renderer)
            })
            .max()
            .unwrap_or_default()
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        let mut overlays = Vec::new();
        let mut children = layout.iter_mut(&mut tree.children);
        if let Some((layout, tree)) = children.next() {
            overlays.extend(self.header.overlay(
                tree,
                layout,
                renderer,
                viewport,
                translation,
                window,
            ));
        }
        if let Some((layout, tree)) = children.next() {
            overlays.extend(self.body.overlay(
                tree,
                layout,
                renderer,
                viewport,
                translation,
                window,
            ));
        }
        if let (Some(footer), Some((layout, tree))) = (self.footer.as_mut(), children.next()) {
            overlays.extend(footer.overlay(tree, layout, renderer, viewport, translation, window));
        }
        overlays
    }
}

/// Returns `pos` shifted so a rectangle of `size` stays inside `bounds`.
/// If larger than the bounds, it is pinned to the origin and the caller scrolls the overflow.
pub fn clamp_to_bounds(pos: Point, size: Size, bounds: Size) -> Point {
    Point::new(
        clamp_axis(pos.x, size.width, bounds.width),
        clamp_axis(pos.y, size.height, bounds.height),
    )
}

fn clamp_axis(origin: f32, length: f32, limit: f32) -> f32 {
    if length >= limit {
        0.0
    } else {
        origin.clamp(0.0, limit - length)
    }
}

/// Returns how far below the menu's top a submenu may start and stay inside the window.
pub fn clamp_submenu_offset(
    offset: f32,
    submenu_height: f32,
    origin_y: f32,
    bounds_height: f32,
) -> f32 {
    let max_offset = (bounds_height - origin_y - submenu_height).max(0.0);
    offset.clamp(0.0, max_offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_uses_the_preferred_width_when_the_window_is_wide() {
        let size = modal_panel_size(512.0, Size::new(800.0, 600.0), 24.0);
        assert_eq!(size, Size::new(512.0, 552.0));
    }

    #[test]
    fn panel_shrinks_to_the_bounds_minus_the_margin() {
        let size = modal_panel_size(512.0, Size::new(400.0, 200.0), 24.0);
        assert_eq!(size, Size::new(352.0, 152.0));
    }

    #[test]
    fn a_tiny_window_does_not_go_negative() {
        let size = modal_panel_size(512.0, Size::new(20.0, 20.0), 24.0);
        assert_eq!(size, Size::new(0.0, 0.0));
    }

    #[test]
    fn pinned_parts_keep_their_height_when_everything_fits() {
        let heights = pinned_heights(40.0, 200.0, Some(30.0), 10.0, 400.0);
        assert_eq!(
            heights,
            PinnedHeights {
                header: 40.0,
                body: 200.0,
                footer: 30.0,
                total: 290.0,
            }
        );
    }

    #[test]
    fn the_body_shrinks_so_the_header_and_footer_stay_in_view() {
        let heights = pinned_heights(40.0, 400.0, Some(30.0), 10.0, 200.0);
        assert_eq!(heights.header, 40.0);
        assert_eq!(heights.footer, 30.0);
        assert_eq!(heights.body, 110.0);
        assert_eq!(heights.total, 200.0);
    }

    #[test]
    fn a_missing_footer_leaves_one_gap() {
        let heights = pinned_heights(40.0, 80.0, None, 10.0, 400.0);
        assert_eq!(heights.footer, 0.0);
        assert_eq!(heights.total, 130.0);
    }

    #[test]
    fn clamp_shifts_up_to_the_bottom_edge() {
        let pos = clamp_to_bounds(
            Point::new(10.0, 400.0),
            Size::new(200.0, 150.0),
            Size::new(500.0, 500.0),
        );
        assert_eq!(pos, Point::new(10.0, 350.0));
    }

    #[test]
    fn clamp_shifts_left_to_the_right_edge() {
        let pos = clamp_to_bounds(
            Point::new(400.0, 10.0),
            Size::new(200.0, 150.0),
            Size::new(500.0, 500.0),
        );
        assert_eq!(pos, Point::new(300.0, 10.0));
    }

    #[test]
    fn a_menu_taller_than_the_window_pins_to_the_origin() {
        let pos = clamp_to_bounds(
            Point::new(80.0, 40.0),
            Size::new(200.0, 800.0),
            Size::new(500.0, 500.0),
        );
        assert_eq!(pos, Point::new(80.0, 0.0));
    }

    #[test]
    fn submenu_offset_is_cut_so_the_panel_stays_on_screen() {
        assert_eq!(clamp_submenu_offset(400.0, 200.0, 0.0, 540.0), 340.0);
        assert_eq!(clamp_submenu_offset(20.0, 80.0, 0.0, 540.0), 20.0);
    }
}
