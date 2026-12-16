use fyndyr::app::settings::*;
use fyndyr::ui::colors::*;
use fyndyr::ui::surfaces::*;
use iced::{Color, Theme};

fn fyndyr_dark() -> Theme {
    Settings::default().theme()
}

fn all_themes() -> Vec<Theme> {
    let mut themes = Theme::ALL.to_vec();
    themes.push(fyndyr_dark());
    themes
}

#[test]
fn test_selected_text_reads_on_the_selection() {
    for theme in all_themes() {
        let surfaces = Surfaces::of(&theme);
        assert!(
            surfaces
                .selection_text
                .relative_contrast(surfaces.selection)
                >= 3.0,
            "{theme}"
        );
    }
}

#[test]
fn test_emphasis_stands_out_from_the_list() {
    for theme in all_themes() {
        let surfaces = Surfaces::of(&theme);
        assert!(
            surfaces.emphasis.relative_contrast(surfaces.list)
                >= surfaces.text.relative_contrast(surfaces.list),
            "{theme}"
        );
    }
}

#[test]
fn test_fyndyr_dark_keeps_its_colors() {
    let surfaces = Surfaces::of(&fyndyr_dark());
    assert_eq!(surfaces.selection, FyndyrColor::FYNDYR_BLUE);
    assert_eq!(surfaces.emphasis, Color::WHITE);
    assert_eq!(surfaces.selection_text, FyndyrColor::WHITE);
}

#[test]
fn test_selection_is_fyndyr_blue_with_white_text_in_every_theme() {
    for theme in all_themes() {
        let surfaces = Surfaces::of(&theme);
        assert_eq!(surfaces.selection, FyndyrColor::FYNDYR_BLUE, "{theme}");
        assert_eq!(surfaces.accent, FyndyrColor::FYNDYR_BLUE, "{theme}");
        assert_eq!(surfaces.selection_text, FyndyrColor::WHITE, "{theme}");
        assert_eq!(
            fyndyr_accent(&theme).base.color,
            FyndyrColor::FYNDYR_BLUE,
            "{theme}"
        );
    }
}
