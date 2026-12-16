//! Small indeterminate spinner shown while a search is still walking folders.
//!
//! Keeps its own clock in the widget tree and requests frames itself, so it needs no subscription or model state.
use iced::advanced::layout;
use iced::advanced::renderer;
use iced::advanced::svg::{self, Svg};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::Meta;
use iced::advanced::{Layout, Shell, Widget};
use iced::mouse;
use iced::time::{Duration, Instant};
use iced::window;
use iced::{Color, Element, Event, Length, Radians, Rectangle, Size};
use std::f32::consts::TAU;
use std::sync::LazyLock;

/// Spinner size, a little smaller than the 13pt status text.
pub const SPINNER_SIZE: f32 = 12.0;

/// Duration of one full turn.
pub const SPINNER_TURN: Duration = Duration::from_millis(900);

/// A faint ring with a quarter arc, painted in one color; the ring keeps its lower opacity.
const SPINNER_SVG: &[u8] =
    br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
<circle cx="8" cy="8" r="6" fill="none" stroke="#000" stroke-opacity="0.22" stroke-width="2"/>
<path d="M8 2 A6 6 0 0 1 14 8" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round"/>
</svg>"##;

static SPINNER_HANDLE: LazyLock<svg::Handle> =
    LazyLock::new(|| svg::Handle::from_memory(SPINNER_SVG));

/// Returns the rotation after `elapsed`, in radians from 0 up to a full turn.
pub fn spinner_rotation(elapsed: Duration, turn: Duration) -> f32 {
    if turn.is_zero() {
        return 0.0;
    }
    let turns = elapsed.as_secs_f32() / turn.as_secs_f32();
    turns.fract() * TAU
}

/// Returns a spinner in the given color.
pub fn spinner<'a, Message: 'a>(color: Color) -> Element<'a, Message> {
    use iced::Widget as _;
    Spinner { color }.boxed()
}

struct Spinner {
    color: Color,
}

struct State {
    start: Instant,
    now: Instant,
}

impl Default for State {
    fn default() -> Self {
        let now = Instant::now();
        Self { start: now, now }
    }
}

impl Meta for Spinner {}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for Spinner
where
    Renderer: svg::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(SPINNER_SIZE), Length::Fixed(SPINNER_SIZE))
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(
            limits,
            Length::Fixed(SPINNER_SIZE),
            Length::Fixed(SPINNER_SIZE),
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            tree.state.downcast_mut::<State>().now = *now;
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let elapsed = state.now.saturating_duration_since(state.start);
        let bounds = layout.bounds();

        renderer.draw_svg(
            Svg {
                handle: SPINNER_HANDLE.clone(),
                color: Some(self.color),
                rotation: Radians(spinner_rotation(elapsed, SPINNER_TURN)),
                opacity: 1.0,
            },
            bounds,
            bounds,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_upright() {
        assert_eq!(spinner_rotation(Duration::ZERO, SPINNER_TURN), 0.0);
    }

    #[test]
    fn half_a_turn_is_half_way_round() {
        let rotation = spinner_rotation(SPINNER_TURN / 2, SPINNER_TURN);
        assert!((rotation - TAU / 2.0).abs() < 1e-4);
    }

    #[test]
    fn wraps_after_each_turn() {
        let rotation = spinner_rotation(SPINNER_TURN * 3 + SPINNER_TURN / 4, SPINNER_TURN);
        assert!((rotation - TAU / 4.0).abs() < 1e-3);
        assert!(spinner_rotation(SPINNER_TURN * 5, SPINNER_TURN) < 1e-3);
    }

    #[test]
    fn zero_length_turn_does_not_spin() {
        assert_eq!(
            spinner_rotation(Duration::from_secs(3), Duration::ZERO),
            0.0
        );
    }
}
