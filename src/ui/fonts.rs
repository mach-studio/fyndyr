use crate::app::model::Fyndyr;
use crate::app::settings::{intern_font_name, Settings};
use iced::advanced::graphics::text::cosmic_text::skrifa::MetadataProvider;
use iced::advanced::graphics::text::cosmic_text::{fontdb, skrifa};
use iced::font::{Family, Weight};
use iced::Font;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// Default UI font bundled in the binary: Inter 4.1 by Rasmus Andersson, under the SIL Open Font License 1.1
/// (assets/fonts/Inter-OFL.txt). One file per weight used: Normal and Semibold.
pub const DEFAULT_FAMILY: &str = "Inter";
pub const DEFAULT_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Inter-Regular.ttf");
pub const DEFAULT_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/Inter-SemiBold.ttf");

/// Every font file embedded in the binary, loaded once at startup.
pub const BUNDLED_FONTS: [&[u8]; 3] = [DEFAULT_REGULAR, DEFAULT_SEMIBOLD, SYMBOLS_NERD_FONT];

pub const SYMBOLS_NERD_FONT: &[u8] =
    include_bytes!("../../assets/fonts/SymbolsNerdFont-Regular.ttf");

pub const ICON_FONT: Font = Font {
    family: Family::Name("Symbols Nerd Font"),
    weight: Weight::Normal,
    ..Font::DEFAULT
};

/// The configured font family as it can be drawn on this system.
///
/// iced only uses a family for weights it has a face for; otherwise the text falls back to another family.
/// So the weights here are ones the family really has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedFont {
    /// The family name as the installed font spells it.
    pub family: &'static str,
    /// Weight for ordinary text: Normal, or the family's closest.
    pub regular: Weight,
    /// Weight for emphasis: Semibold, or the family's closest.
    pub emphasis: Weight,
}

impl ResolvedFont {
    /// Returns the bundled Inter, which has Regular and SemiBold faces.
    pub const DEFAULT: ResolvedFont = ResolvedFont {
        family: DEFAULT_FAMILY,
        regular: Weight::Normal,
        emphasis: Weight::Semibold,
    };

    pub fn regular_font(&self) -> Font {
        Font {
            family: Family::Name(self.family),
            weight: self.regular,
            ..Font::DEFAULT
        }
    }

    pub fn emphasis_font(&self) -> Font {
        Font {
            weight: self.emphasis,
            ..self.regular_font()
        }
    }
}

/// Returns the settings' font family, resolved against the installed fonts. Cached per family name.
pub fn resolve_font(settings: &Settings) -> ResolvedFont {
    static RESOLVED: LazyLock<Mutex<HashMap<String, ResolvedFont>>> =
        LazyLock::new(Default::default);

    let name = settings.font_family_name.trim();
    // Inter is bundled and loads after the first frame, so isn't looked up
    if name.is_empty() || name == DEFAULT_FAMILY {
        return ResolvedFont::DEFAULT;
    }

    // A poisoned cache may be inconsistent, so it starts afresh
    let mut resolved = RESOLVED.lock().unwrap_or_else(|poisoned| {
        let mut resolved = poisoned.into_inner();
        resolved.clear();
        RESOLVED.clear_poison();
        resolved
    });
    if let Some(font) = resolved.get(name) {
        return *font;
    }

    let found = {
        // TODO: iced's own font database, only read here, so a poisoned lock is still used
        let mut font_system = iced::advanced::graphics::text::font_system()
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        resolve_in_database(name, font_system.raw().db())
    };
    let font = found.unwrap_or_else(|| {
        tracing::warn!(
            "Font \u{201c}{name}\u{201d} (font_family_name in settings.toml) isn\u{2019}t installed, so {DEFAULT_FAMILY} is used instead."
        );
        ResolvedFont::DEFAULT
    });
    tracing::debug!("Font \u{201c}{name}\u{201d} resolved to {font:?}");
    resolved.insert(name.to_string(), font);
    font
}

/// Finds a family (ignoring case) in a font database and the weights to use for it.
/// Returns `None` if no face belongs to that family.
pub fn resolve_in_database(name: &str, db: &fontdb::Database) -> Option<ResolvedFont> {
    let faces: Vec<&fontdb::FaceInfo> = db
        .faces()
        .filter(|face| {
            face.families
                .iter()
                .any(|(family, _)| family.eq_ignore_ascii_case(name))
        })
        .collect();
    let first = faces.first()?;

    let family = first
        .families
        .iter()
        .find(|(family, _)| family == name)
        .or_else(|| {
            first
                .families
                .iter()
                .find(|(family, _)| family.eq_ignore_ascii_case(name))
        })
        .map(|(family, _)| intern_font_name(family))?;

    // Upright faces only, unless the family has only italics
    let upright: Vec<&fontdb::FaceInfo> = faces
        .iter()
        .copied()
        .filter(|face| face.style == fontdb::Style::Normal)
        .collect();
    let faces = if upright.is_empty() { faces } else { upright };

    let weights: Vec<u16> = faces.iter().map(|face| face.weight.0).collect();
    let variable: Vec<(f32, f32)> = faces
        .iter()
        .filter_map(|face| weight_axis(db, face.id))
        .collect();

    let pick = |desired: Weight| {
        let wanted = weight_number(desired);
        if variable
            .iter()
            .any(|(min, max)| (*min..=*max).contains(&(wanted as f32)))
        {
            desired
        } else {
            closest_weight(wanted, &weights).unwrap_or(desired)
        }
    };

    Some(ResolvedFont {
        family,
        regular: pick(Weight::Normal),
        emphasis: pick(Weight::Semibold),
    })
}

/// Returns a variable font's weight range, if the face has one.
fn weight_axis(db: &fontdb::Database, id: fontdb::ID) -> Option<(f32, f32)> {
    db.with_face_data(id, |data, index| {
        let font = skrifa::FontRef::from_index(data, index).ok()?;
        let axis = font
            .axes()
            .iter()
            .find(|axis| axis.tag() == skrifa::Tag::new(b"wght"))?;
        Some((axis.min_value(), axis.max_value()))
    })
    .flatten()
}

/// Returns the weight CSS would pick for `desired` among those a family has.
/// Weights iced can't request (350, 450, ...) are left out.
pub fn closest_weight(desired: u16, available: &[u16]) -> Option<Weight> {
    let mut weights: Vec<u16> = available
        .iter()
        .copied()
        .filter(|weight| weight_from_number(*weight).is_some())
        .collect();
    weights.sort_unstable();
    weights.dedup();

    let at_or_above = |from: u16| weights.iter().copied().find(|w| *w >= from);
    let below = |to: u16| weights.iter().copied().rev().find(|w| *w < to);

    // https://www.w3.org/TR/css-fonts-4/#font-style-matching
    let chosen = if (400..=500).contains(&desired) {
        weights
            .iter()
            .copied()
            .find(|w| (desired..=500).contains(w))
            .or_else(|| below(desired))
            .or_else(|| at_or_above(501))
    } else if desired < 400 {
        below(desired + 1).or_else(|| at_or_above(desired + 1))
    } else {
        at_or_above(desired).or_else(|| below(desired))
    };
    chosen.and_then(weight_from_number)
}

fn weight_number(weight: Weight) -> u16 {
    match weight {
        Weight::Thin => 100,
        Weight::ExtraLight => 200,
        Weight::Light => 300,
        Weight::Normal => 400,
        Weight::Medium => 500,
        Weight::Semibold => 600,
        Weight::Bold => 700,
        Weight::ExtraBold => 800,
        Weight::Black => 900,
    }
}

fn weight_from_number(number: u16) -> Option<Weight> {
    Some(match number {
        100 => Weight::Thin,
        200 => Weight::ExtraLight,
        300 => Weight::Light,
        400 => Weight::Normal,
        500 => Weight::Medium,
        600 => Weight::Semibold,
        700 => Weight::Bold,
        800 => Weight::ExtraBold,
        900 => Weight::Black,
        _ => return None,
    })
}

/// Returns the app-wide default font, used by text without its own `.font()`.
pub fn default_font(settings: &Settings) -> Font {
    resolve_font(settings).regular_font()
}

pub fn text_font(model: &Fyndyr) -> Font {
    resolve_font(&model.settings).regular_font()
}

/// Returns the user's font for emphasis: Semibold, or the nearest weight the family has.
pub fn semibold_text_font(model: &Fyndyr) -> Font {
    resolve_font(&model.settings).emphasis_font()
}

pub fn sidebar_font(model: &Fyndyr, selected: bool) -> Font {
    if selected {
        semibold_text_font(model)
    } else {
        text_font(model)
    }
}
