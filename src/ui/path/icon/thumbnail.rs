//! Image thumbnails in icon view, with a soft drop shadow like the one in `text-page.svg`.
//!
//! iced draws a container's shadow around its bounds, so the thumbnail is wrapped in a container
//! the size of the drawn picture, and the shadow hugs it. The picture is fitted into the slot
//! less the room the shadow needs below it, so the shadow stays above the name.
//! Pictures with transparency get no shadow, which would show through as a rectangle.

use crate::app::message::Message;
use iced::alignment::Horizontal;
use iced::widget::image::Handle as ImageHandle;
use iced::widget::Widget;
use iced::widget::{container, image};
use iced::{Color, Element, Padding, Shadow, Size, Vector};

/// A thumbnail and what icon view needs to draw its shadow, computed once when loaded.
#[derive(Debug, Clone)]
pub struct Thumbnail {
    pub handle: ImageHandle,
    /// The picture's size in pixels, as iced draws it (after EXIF orientation). `None` if unreadable.
    pub pixels: Option<Size<u32>>,
    /// Whether every pixel is fully opaque.
    pub opaque: bool,
}

// A subtle shadow, lighter and softer than text-page.svg's: black at 25%, offset down and blurred widely.
// Sized for the default 80-tall slot and scaled with it.
const SHADOW_ALPHA: f32 = 0.25;
const SHADOW_OFFSET: f32 = 1.5;
const SHADOW_BLUR: f32 = 6.0;
const DEFAULT_SLOT_HEIGHT: f32 = 80.0;
/// How far the blur spreads past the picture, in blur radii, on the GPU renderer (wgpu, used on the Mac and Hyprland),
/// where it fades within about one radius.
const BLUR_SPREAD: f32 = 1.0;

/// Returns the shadow of a thumbnail in a slot `slot_height` tall.
pub fn thumbnail_shadow(slot_height: f32) -> Shadow {
    let scale = slot_height / DEFAULT_SLOT_HEIGHT;
    Shadow {
        color: Color::BLACK.scale_alpha(SHADOW_ALPHA),
        offset: Vector::new(0.0, SHADOW_OFFSET * scale),
        blur_radius: SHADOW_BLUR * scale,
    }
}

/// Returns the room kept below a picture for its shadow. Above and beside it, the shadow spills into the tile's padding.
pub fn shadow_room_below(slot_height: f32) -> f32 {
    let shadow = thumbnail_shadow(slot_height);
    shadow.offset.y + BLUR_SPREAD * shadow.blur_radius
}

/// Returns the size a picture of `pixels` is drawn at in `slot`, fitted as iced's `ContentFit::Contain`.
pub fn fitted_size(pixels: Size<u32>, slot: Size) -> Size {
    let (width, height) = (pixels.width as f32, pixels.height as f32);
    if width <= 0.0 || height <= 0.0 || slot.width <= 0.0 || slot.height <= 0.0 {
        return Size::ZERO;
    }
    let scale = (slot.width / width).min(slot.height / height);
    Size::new(width * scale, height * scale)
}

/// Returns the drawn size of a shadowed picture, fitted into the slot less the shadow's room below, and its top offset.
pub fn shadowed_fit(pixels: Size<u32>, slot: Size) -> (Size, f32) {
    let below = shadow_room_below(slot.height);
    let inner_height = slot.height - below;
    let fitted = fitted_size(pixels, Size::new(slot.width, inner_height));
    let top = (inner_height - fitted.height) / 2.0;
    (fitted, top)
}

/// Returns a thumbnail in a slot of `width` by `height`, with its shadow if opaque and of known size.
pub fn thumbnail<'a>(thumbnail: &Thumbnail, width: f32, height: f32) -> Element<'a, Message> {
    let picture = image(thumbnail.handle.clone());
    let Some(pixels) = thumbnail.pixels.filter(|_| thumbnail.opaque) else {
        return picture.width(width).height(height).boxed();
    };
    let (fitted, top) = shadowed_fit(pixels, Size::new(width, height));
    if fitted.width <= 0.0 || fitted.height <= 0.0 {
        return picture.width(width).height(height).boxed();
    }
    let shadow = thumbnail_shadow(height);
    container(
        container(picture.width(fitted.width).height(fitted.height)).style(move |_| {
            container::Style {
                shadow,
                ..Default::default()
            }
        }),
    )
    .width(width)
    .height(height)
    .padding(Padding {
        top,
        ..Padding::ZERO
    })
    .align_x(Horizontal::Center)
    .boxed()
}

/// Returns the size of the picture in `bytes`, as iced draws it, and whether it is opaque; `None` if it can't be decoded.
pub fn inspect(bytes: &[u8]) -> Option<(Size<u32>, bool)> {
    use ::image::metadata::Orientation;
    use ::image::{ImageDecoder, ImageReader};
    let mut decoder = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = ::image::DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(orientation);
    let rgba = picture.into_rgba8();
    let size = Size::new(rgba.width(), rgba.height());
    let opaque = rgba.pixels().all(|pixel| pixel.0[3] == 255);
    Some((size, opaque))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLOT: Size = Size::new(200.0, 80.0);

    fn close(a: Size, b: Size) -> bool {
        (a.width - b.width).abs() < 0.01 && (a.height - b.height).abs() < 0.01
    }

    #[test]
    fn a_landscape_picture_fills_the_slot_by_its_limiting_side() {
        assert!(close(
            fitted_size(Size::new(1000, 250), SLOT),
            Size::new(200.0, 50.0)
        ));

        assert!(close(
            fitted_size(Size::new(300, 200), SLOT),
            Size::new(120.0, 80.0)
        ));
    }

    #[test]
    fn a_portrait_picture_is_limited_by_the_slot_height() {
        assert!(close(
            fitted_size(Size::new(600, 1200), SLOT),
            Size::new(40.0, 80.0)
        ));
    }

    #[test]
    fn a_square_picture_is_as_tall_as_the_slot() {
        assert!(close(
            fitted_size(Size::new(512, 512), SLOT),
            Size::new(80.0, 80.0)
        ));
    }

    #[test]
    fn small_pictures_are_made_bigger_and_big_ones_smaller() {
        assert!(close(
            fitted_size(Size::new(20, 10), SLOT),
            Size::new(160.0, 80.0)
        ));
        assert!(close(
            fitted_size(Size::new(4000, 3000), SLOT),
            Size::new(106.6667, 80.0)
        ));
    }

    #[test]
    fn an_empty_picture_has_no_size() {
        assert_eq!(fitted_size(Size::new(0, 10), SLOT), Size::ZERO);
    }

    fn png(pixels: &[[u8; 4]]) -> Vec<u8> {
        let picture =
            ::image::RgbaImage::from_raw(pixels.len() as u32, 1, pixels.concat()).unwrap();
        let mut out = std::io::Cursor::new(Vec::new());
        picture
            .write_to(&mut out, ::image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn opaque_pictures_are_opaque_and_transparent_ones_are_not() {
        let opaque = png(&[[255, 0, 0, 255], [0, 255, 0, 255]]);
        assert_eq!(inspect(&opaque), Some((Size::new(2, 1), true)));
        let transparent = png(&[[255, 0, 0, 255], [0, 255, 0, 254]]);
        assert_eq!(inspect(&transparent), Some((Size::new(2, 1), false)));
        let clear = png(&[[255, 0, 0, 0]]);
        assert_eq!(inspect(&clear), Some((Size::new(1, 1), false)));
    }

    #[test]
    fn what_is_not_a_picture_has_no_size() {
        assert_eq!(inspect(b"not a picture"), None);
    }
}
