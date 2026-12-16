use fyndyr::app::settings::*;
use fyndyr::ui::fonts::*;
use iced::advanced::graphics::text::cosmic_text::fontdb;
use iced::font::{Family, Weight};
use std::sync::Arc;

fn bundled_database() -> fontdb::Database {
    let mut db = fontdb::Database::new();
    for font in BUNDLED_FONTS {
        db.load_font_source(fontdb::Source::Binary(Arc::new(font)));
    }
    db
}

#[test]
fn test_regular_bold_family_uses_bold_for_emphasis() {
    // Regular and Bold only; Semibold would make iced fall back to another family
    assert_eq!(closest_weight(600, &[400, 700]), Some(Weight::Bold));
    assert_eq!(closest_weight(400, &[400, 700]), Some(Weight::Normal));
}

#[test]
fn test_closest_weight_follows_css_matching() {
    assert_eq!(
        closest_weight(600, &[400, 600, 700]),
        Some(Weight::Semibold)
    );

    assert_eq!(closest_weight(600, &[300, 500]), Some(Weight::Medium));
    // CSS matching: Regular falls to 500, then lighter, then heavier
    assert_eq!(closest_weight(400, &[500, 700]), Some(Weight::Medium));
    assert_eq!(closest_weight(400, &[300, 700]), Some(Weight::Light));
    assert_eq!(closest_weight(400, &[700]), Some(Weight::Bold));

    assert_eq!(closest_weight(600, &[400]), Some(Weight::Normal));
}

#[test]
fn test_closest_weight_skips_weights_iced_cannot_ask_for() {
    // A 450 "Book" face can't be reached through iced's Weight steps
    assert_eq!(closest_weight(400, &[450, 700]), Some(Weight::Bold));
    assert_eq!(closest_weight(400, &[450]), None);
}

#[test]
fn test_resolves_bundled_inter_weights() {
    let font = resolve_in_database("Inter", &bundled_database()).unwrap();
    assert_eq!(font.family, "Inter");
    assert_eq!(font.regular, Weight::Normal);
    assert_eq!(font.emphasis, Weight::Semibold);
}

#[test]
fn test_family_lookup_ignores_case_and_keeps_the_fonts_spelling() {
    let font = resolve_in_database("symbols nerd font", &bundled_database()).unwrap();
    assert_eq!(font.family, "Symbols Nerd Font");

    assert_eq!(font.emphasis, Weight::Normal);
}

#[test]
fn test_missing_family_is_not_resolved() {
    assert_eq!(
        resolve_in_database("Comic Sans MS", &bundled_database()),
        None
    );
}

#[test]
fn test_default_family_resolves_without_a_lookup() {
    let font = resolve_font(&Settings::default());
    assert_eq!(font, ResolvedFont::DEFAULT);
    assert_eq!(
        default_font(&Settings::default()).family,
        Family::Name("Inter")
    );
    assert_eq!(font.emphasis_font().weight, Weight::Semibold);
}

#[test]
fn test_system_regular_bold_family_resolves_to_bold() {
    // Runs only where DejaVu Sans is installed
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    if let Some(font) = resolve_in_database("DejaVu Sans", &db) {
        assert_eq!(font.family, "DejaVu Sans");
        assert_eq!(font.regular, Weight::Normal);
        assert_eq!(font.emphasis, Weight::Bold);
    }
}

/// Non-ASCII text uses font fallback, so CJK characters come from an installed font.
/// Building iced with `basic-shaping` would draw them as boxes.
#[test]
fn test_names_beyond_ascii_are_shaped_with_font_fallback() {
    use iced::advanced::graphics::text::{cosmic_text::Shaping as Engine, to_shaping};
    use iced::advanced::text::Shaping;
    assert_eq!(
        to_shaping(Shaping::default(), "日本語.txt"),
        Engine::Advanced
    );
    assert_eq!(to_shaping(Shaping::default(), "café"), Engine::Advanced);
}

/// With a CJK font installed, a Japanese name in the UI font is drawn from that font, not as boxes.
#[test]
#[ignore = "needs a CJK system font, such as noto-fonts-cjk"]
fn test_japanese_falls_back_to_an_installed_cjk_font() {
    use iced::advanced::graphics::text::cosmic_text::{Attrs, Buffer, Family, Metrics};
    use iced::advanced::graphics::text::{font_system, to_shaping};
    use iced::advanced::text::Shaping;
    let mut fonts = font_system()
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for font in BUNDLED_FONTS {
        fonts.load_font(font.into());
    }
    let fonts = fonts.raw();
    let text = "日本語";
    let mut buffer = Buffer::new(fonts, Metrics::new(13.0, 18.0));
    let attrs = Attrs::new().family(Family::Name(ResolvedFont::DEFAULT.family));
    buffer.set_text(text, &attrs, to_shaping(Shaping::default(), text), None);
    buffer.shape_until_scroll(fonts, false);

    let glyphs: Vec<_> = buffer
        .layout_runs()
        .flat_map(|run| run.glyphs.iter())
        .map(|glyph| (glyph.glyph_id, glyph.font_id))
        .collect();
    assert_eq!(glyphs.len(), 3);
    for (glyph_id, font_id) in glyphs {
        let face = fonts.db().face(font_id).unwrap();
        assert_ne!(glyph_id, 0, "a box from {}", face.families[0].0);
        assert_ne!(face.families[0].0, DEFAULT_FAMILY);
    }
}
