//! Notices a press outside one widget, such as the rename field, before any other part of the window.
//!
//! Wraps the window and passes events through. While armed, a press outside the widget with the given id
//! sends its message first, then continues to whatever is under it, so a click elsewhere is handled after
//! the rename it ends (a host switch can't precede the rename typed for that host).
//!
//! The widget is located where it is drawn, through scrolled areas, so presses on it are left alone.
//! If it isn't drawn, every press is outside it.
use iced::advanced::layout;
use iced::advanced::mouse;
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::operation::{Scrollable, TextInput};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Id, Meta, Operation};
use iced::advanced::{Layout, Shell, Widget};
use iced::{touch, Element, Event, Length, Point, Rectangle, Size, Vector};

/// Wraps `content`; while `on_click_away` is set, a press outside the text field `field` sends it first.
pub fn click_away<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
    field: impl Into<Id>,
    on_click_away: Option<Message>,
) -> ClickAway<'a, Message, Theme, Renderer> {
    ClickAway {
        content: content.into(),
        field: field.into(),
        on_click_away,
    }
}

pub struct ClickAway<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    field: Id,
    on_click_away: Option<Message>,
}

/// Returns where a press went down (any mouse button or a finger), if the event is one.
pub fn press_position(event: &Event, cursor: mouse::Cursor) -> Option<Point> {
    match event {
        Event::Mouse(mouse::Event::ButtonPressed(_)) => match cursor {
            mouse::Cursor::Available(p)
            | mouse::Cursor::Levitating(p)
            | mouse::Cursor::Obstructed(p) => Some(p),
            mouse::Cursor::Unavailable => None,
        },
        Event::Touch(touch::Event::FingerPressed { position, .. }) => Some(*position),
        _ => None,
    }
}

/// Returns whether `press` is outside `field` (window coordinates); an unshown field is outside every press.
pub fn is_away(press: Point, field: Option<Rectangle>) -> bool {
    !field.is_some_and(|field| field.contains(press))
}

/// Returns where the text field `id` is shown, adjusted for scrolled areas and clipped to them.
pub fn shown_bounds<Message, Theme, Renderer>(
    content: &mut impl Widget<Message, Theme, Renderer>,
    tree: &mut Tree,
    layout: Layout,
    renderer: &Renderer,
    viewport: &Rectangle,
    id: &Id,
) -> Option<Rectangle> {
    let mut find = FindShown {
        id: id.clone(),
        offset: Vector::ZERO,
        clip: None,
        entering: None,
        found: None,
    };
    find.traverse(&mut |operation| {
        content.operate(tree, layout, viewport, renderer, operation);
    });
    find.found.flatten()
}

/// Finds one text field, tracking the scroll offsets and visible areas around it.
struct FindShown {
    id: Id,
    /// Total scroll offset here: window = here - offset.
    offset: Vector,
    /// Visible area of the scrolled areas around here, in window coordinates.
    clip: Option<Rectangle>,
    /// A scrolled area just seen, to be entered by the next traversal.
    entering: Option<(Vector, Rectangle)>,
    /// The field, once seen: where it is shown, or `None` if scrolled out of sight.
    found: Option<Option<Rectangle>>,
}

impl Operation for FindShown {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        if self.found.is_some() {
            return;
        }
        let outside = (self.offset, self.clip);
        if let Some((translation, shown)) = self.entering.take() {
            self.offset += translation;
            self.clip = Some(match self.clip {
                Some(clip) => clip.intersection(&shown).unwrap_or_default(),
                None => shown,
            });
        }
        operate(self);
        (self.offset, self.clip) = outside;
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        _content: Size,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        // A scrollable reports itself, then traverses its content
        self.entering = Some((translation, bounds - self.offset));
    }

    fn text_input(&mut self, id: Option<&Id>, bounds: Rectangle, _state: &mut dyn TextInput) {
        if self.found.is_none() && id == Some(&self.id) {
            let on_screen = bounds - self.offset;
            self.found = Some(match self.clip {
                Some(clip) => clip.intersection(&on_screen),
                None => Some(on_screen),
            });
        }
    }
}

impl<Message, Theme, Renderer> Meta for ClickAway<'_, Message, Theme, Renderer> {}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for ClickAway<'_, Message, Theme, Renderer>
where
    Message: Clone,
    Renderer: renderer::Renderer,
{
    fn size(&self) -> Size<Length> {
        self.content.size()
    }

    fn tag(&self) -> tree::Tag {
        self.content.tag()
    }

    fn state(&self) -> tree::State {
        self.content.state()
    }

    fn diff(&mut self, tree: &mut Tree) {
        self.content.diff(tree);
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        self.content.layout(tree, renderer, limits);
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
        self.content
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .operate(tree, layout, viewport, renderer, operation);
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
        if let (Some(message), Some(press)) = (&self.on_click_away, press_position(event, cursor)) {
            let field = shown_bounds(
                &mut self.content,
                tree,
                layout,
                renderer,
                viewport,
                &self.field,
            );
            if is_away(press, field) {
                // Sent first, so it's handled before the press
                shell.publish(message.clone());
            }
        }

        self.content
            .update(tree, event, layout, cursor, renderer, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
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
        self.content
            .overlay(tree, layout, renderer, viewport, translation, window)
    }
}

impl<'a, Message, Theme, Renderer> From<ClickAway<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: 'a,
    Renderer: renderer::Renderer + 'a,
{
    fn from(click_away: ClickAway<'a, Message, Theme, Renderer>) -> Self {
        click_away._boxed()
    }
}
