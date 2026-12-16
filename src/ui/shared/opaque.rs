//! A layer that keeps mouse presses from reaching what is below it, always laid out at the origin.
//!
//! Like iced's `opaque`, with two differences. It never reuses another widget's state: iced reuses
//! state trees by position when widgets look alike, and `opaque` doesn't reset the reused content position,
//! so a dialog opened after a notice (both columns) was drawn where the notice had been, off the window.
//! And it places its content at the origin each time.
use iced::advanced::layout;
use iced::advanced::mouse;
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Meta, Operation, Widget};
use iced::advanced::{Layout, Shell};
use iced::{Event, Length, Rectangle, Size, Vector};

/// Wraps `content` as a layer that captures mouse presses over it.
pub fn opaque<W>(content: W) -> Opaque<W> {
    Opaque { content }
}

pub struct Opaque<W> {
    content: W,
}

/// Marks the state tree as this layer's own, so it never matches another widget kind.
struct Layer;

impl<W> Meta for Opaque<W> {}

impl<W, Message, Theme, Renderer> Widget<Message, Theme, Renderer> for Opaque<W>
where
    W: Widget<Message, Theme, Renderer>,
    Renderer: renderer::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Layer>()
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        self.content.layout(&mut tree.children[0], renderer, limits);
        tree.children[0].translation = Vector::ZERO;
        tree.size = tree.children[0].size;
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if let Some((layout, tree)) = layout.iter(&tree.children).next() {
            self.content
                .draw(tree, renderer, theme, style, layout, cursor, viewport);
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some((layout, tree)) = layout.iter_mut(&mut tree.children).next() {
            self.content
                .operate(tree, layout, viewport, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let Some((layout, tree)) = layout.iter_mut(&mut tree.children).next() else {
            return;
        };
        let is_press = matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)));

        self.content
            .update(tree, event, layout, cursor, renderer, shell, viewport);

        if is_press && cursor.is_over(layout.bounds()) {
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let Some((layout, tree)) = layout.iter(&tree.children).next() else {
            return mouse::Interaction::None;
        };
        let interaction = self
            .content
            .mouse_interaction(tree, layout, cursor, viewport, renderer);

        if interaction == mouse::Interaction::None && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Idle
        } else {
            interaction
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, Message, Theme, Renderer>> {
        let Some((layout, tree)) = layout.iter_mut(&mut tree.children).next() else {
            return Vec::new();
        };
        self.content
            .overlay(tree, layout, renderer, viewport, translation, window)
    }
}
