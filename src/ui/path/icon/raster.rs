//! The icon view's folder and file icons as ready-made pictures.
//!
//! iced rasterizes an SVG on the UI thread and may discard it between frames, which with blur filters
//! stalled opening a folder or switching to icon view. Here icons are rasterized once per tile size and
//! scale on a background thread with iced's software renderer and cached. Until ready, the SVG is drawn as before.

use crate::app::message::Message;
use crate::ui::icons::Icon;
use iced::advanced::renderer::{Headless, Renderer as _, Settings};
use iced::advanced::svg::{Renderer as _, Svg};
use iced::widget::image::Handle as ImageHandle;
use iced::widget::svg::Handle as SvgHandle;
use iced::widget::Image;
use iced::{Color, Element, Length, Rectangle, Size, Widget};
use std::collections::HashMap;

/// Every icon a tile can show: folders (full and empty) and file kinds.
pub const GRID_ICONS: &[Icon] = &[
    Icon::Desktop,
    Icon::DesktopEmpty,
    Icon::Documents,
    Icon::DocumentsEmpty,
    Icon::Downloads,
    Icon::DownloadsEmpty,
    Icon::HomeFolder,
    Icon::Library,
    Icon::LibraryEmpty,
    Icon::Movies,
    Icon::MoviesEmpty,
    Icon::Music,
    Icon::MusicEmpty,
    Icon::Pictures,
    Icon::PicturesEmpty,
    Icon::Projects,
    Icon::ProjectsEmpty,
    Icon::Public,
    Icon::PublicEmpty,
    Icon::Trash,
    Icon::TrashEmpty,
    Icon::PlainFolder,
    Icon::PlainFolderEmpty,
    Icon::File,
    Icon::Application,
    Icon::Archive,
    Icon::Config,
    Icon::Audio,
    Icon::Document,
    Icon::Image,
    Icon::Pdf,
    Icon::Source,
    Icon::Spreadsheet,
    Icon::Text,
    Icon::TextPage,
    Icon::Video,
];

/// Device pixels of an icon's slot: the tile's thumbnail slot at the window's scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SlotPixels {
    pub width: u32,
    pub height: u32,
}

impl SlotPixels {
    pub fn of(width: f32, height: f32, scale: f32) -> Self {
        Self {
            width: (width * scale).round().max(1.0) as u32,
            height: (height * scale).round().max(1.0) as u32,
        }
    }
}

/// The finished icons for one slot size, and what is being made.
#[derive(Debug, Default)]
pub struct IconRasters {
    /// The window's system scale, once known; the app's zoom is applied on top.
    window_scale: Option<f32>,
    slot: Option<SlotPixels>,
    ready: HashMap<Icon, ImageHandle>,
    pending: Option<SlotPixels>,
}

impl IconRasters {
    pub fn set_window_scale(&mut self, scale: f32) {
        if scale > 0.0 {
            self.window_scale = Some(scale);
        }
    }

    /// Icons are made only once the scale is known, so none are made twice.
    pub fn knows_window_scale(&self) -> bool {
        self.window_scale.is_some()
    }

    /// Returns the scale icons are drawn at: the system's (1 until known) times the app's zoom.
    pub fn scale(&self, app_scale: f32) -> f32 {
        self.window_scale.unwrap_or(1.0) * app_scale
    }

    /// Returns the finished picture of `icon` for this slot, if ready.
    pub fn get(&self, icon: Icon, slot: SlotPixels) -> Option<&ImageHandle> {
        (self.slot == Some(slot))
            .then(|| self.ready.get(&icon))
            .flatten()
    }

    /// Returns `icon` in a slot of `width` by `height` (logical pixels), from its finished picture if any.
    pub fn view(
        &self,
        icon: Icon,
        width: f32,
        height: f32,
        scale: f32,
    ) -> Element<'static, Message> {
        match self.get(icon, SlotPixels::of(width, height, scale)) {
            Some(handle) => Image::new(handle.clone())
                .width(Length::Fixed(width))
                .height(Length::Fixed(height))
                .boxed(),
            None => icon.view(width, height),
        }
    }

    /// Returns the slot to make icons for, if they are neither ready nor being made.
    pub fn wanted(&self, slot: SlotPixels) -> Option<SlotPixels> {
        (self.slot != Some(slot) && self.pending != Some(slot)).then_some(slot)
    }

    pub fn start(&mut self, slot: SlotPixels) {
        self.pending = Some(slot);
    }

    /// Keeps icons made for `slot`, the size last asked for. Batches for abandoned sizes are dropped;
    /// an empty batch (no software renderer) leaves the SVGs drawn as before, without asking again.
    pub fn finish(&mut self, slot: SlotPixels, icons: Vec<(Icon, ImageHandle)>) {
        if self.pending != Some(slot) {
            return;
        }
        self.pending = None;
        self.slot = Some(slot);
        self.ready = icons.into_iter().collect();
    }
}

/// Rasterizes `icons` to fit `slot` as the SVG widget would. Returns empty if no software renderer could be made.
pub fn rasterize(icons: &[Icon], slot: SlotPixels) -> Vec<(Icon, ImageHandle)> {
    let Some(mut renderer) = software_renderer() else {
        tracing::warn!("No software renderer for the icon view's icons");
        return Vec::new();
    };
    icons
        .iter()
        .map(|&icon| (icon, draw(&mut renderer, icon.svg_handle(), slot)))
        .collect()
}

fn software_renderer() -> Option<iced::Renderer> {
    futures::executor::block_on(<iced::Renderer as Headless>::new(
        Settings::default(),
        Some("software"),
    ))
}

fn draw(renderer: &mut iced::Renderer, handle: &SvgHandle, slot: SlotPixels) -> ImageHandle {
    let size = fitted(renderer.measure_svg(handle), slot);
    let bounds = Rectangle::with_size(Size::new(size.width as f32, size.height as f32));
    renderer.reset(bounds);
    renderer.draw_svg(Svg::new(handle.clone()), bounds, bounds);
    let mut pixels = renderer.screenshot(size, 1.0, Color::TRANSPARENT);
    unpremultiply(&mut pixels);
    ImageHandle::from_rgba(size.width, size.height, pixels)
}

/// Returns the largest size with the SVG's proportions that fits the slot.
fn fitted(natural: Size<u32>, slot: SlotPixels) -> Size<u32> {
    if natural.width == 0 || natural.height == 0 {
        return Size::new(slot.width, slot.height);
    }
    let scale =
        (slot.width as f32 / natural.width as f32).min(slot.height as f32 / natural.height as f32);
    Size::new(
        ((natural.width as f32 * scale).round() as u32).clamp(1, slot.width),
        ((natural.height as f32 * scale).round() as u32).clamp(1, slot.height),
    )
}

/// Converts the software renderer's premultiplied pixels to plain RGBA.
fn unpremultiply(pixels: &mut [u8]) {
    for [r, g, b, a] in pixels.as_chunks_mut::<4>().0 {
        let alpha = u16::from(*a);
        if alpha != 0 && alpha != 255 {
            for channel in [r, g, b] {
                *channel = ((u16::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(handle: &ImageHandle) -> (u32, u32, Vec<u8>) {
        match handle {
            ImageHandle::Rgba {
                width,
                height,
                pixels,
                ..
            } => (*width, *height, pixels.to_vec()),
            other => panic!("not a picture in memory: {other:?}"),
        }
    }

    fn square(fill: &str) -> SvgHandle {
        SvgHandle::from_memory(format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" {fill}/></svg>"#
        ).into_bytes())
    }

    #[test]
    fn colors_come_out_in_rgba_order_with_plain_alpha() {
        let mut renderer = software_renderer().expect("software renderer");
        let slot = SlotPixels {
            width: 8,
            height: 8,
        };

        let (_, _, opaque) = pixels(&draw(&mut renderer, &square(r##"fill="#ff0000""##), slot));
        assert_eq!(&opaque[..4], &[255, 0, 0, 255]);

        let half = r##"fill="#0080ff" fill-opacity="0.5""##;
        let (_, _, translucent) = pixels(&draw(&mut renderer, &square(half), slot));
        let [r, g, b, a] = [
            translucent[0],
            translucent[1],
            translucent[2],
            translucent[3],
        ];
        assert!((126..=129).contains(&a), "alpha {a}");

        assert_eq!(r, 0);
        assert!((126..=130).contains(&g), "green {g}");
        assert!(b >= 253, "blue {b}");
    }

    #[test]
    fn a_picture_keeps_the_artwork_shape_inside_the_slot() {
        assert_eq!(
            fitted(
                Size::new(512, 435),
                SlotPixels {
                    width: 200,
                    height: 80
                }
            ),
            Size::new(94, 80)
        );
        assert_eq!(
            fitted(
                Size::new(512, 512),
                SlotPixels {
                    width: 400,
                    height: 160
                }
            ),
            Size::new(160, 160)
        );
        assert_eq!(
            fitted(
                Size::new(0, 0),
                SlotPixels {
                    width: 4,
                    height: 2
                }
            ),
            Size::new(4, 2)
        );
    }

    #[test]
    fn unpremultiplying_restores_plain_colors() {
        let mut data = [64, 32, 0, 128, 10, 20, 30, 255, 0, 0, 0, 0];
        unpremultiply(&mut data);
        assert_eq!(data, [128, 64, 0, 128, 10, 20, 30, 255, 0, 0, 0, 0]);
    }
}
