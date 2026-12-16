use fyndyr::app::settings::*;
use fyndyr::ui::styles::*;
use fyndyr::ui::surfaces::*;
use iced::widget::text_input::Status;
use iced::{Background, Theme};

fn all_themes() -> Vec<Theme> {
    let mut themes = Theme::ALL.to_vec();
    themes.push(Settings::default().theme());
    themes
}

fn statuses() -> [Status; 4] {
    [
        Status::Active,
        Status::Hovered,
        Status::Focused { is_hovered: false },
        Status::Focused { is_hovered: true },
    ]
}

fn background_color(style: &iced::widget::text_input::Style) -> iced::Color {
    match style.background {
        Background::Color(color) => color,
        other => panic!("expected a flat color, got {other:?}"),
    }
}

#[test]
fn test_rename_field_reads_as_an_edit_box_not_the_selection() {
    for theme in all_themes() {
        let surfaces = Surfaces::of(&theme);
        for status in statuses() {
            let style = rename_field_style(&theme, status);
            let background = background_color(&style);
            assert_ne!(background, surfaces.selection, "{theme}");
            assert_eq!(background, surfaces.list, "{theme}");
        }
    }
}

#[test]
fn test_rename_text_reads_on_the_field() {
    for theme in all_themes() {
        let style = rename_field_style(&theme, Status::Focused { is_hovered: false });
        assert!(
            style.value.relative_contrast(background_color(&style)) >= 3.0,
            "{theme}"
        );
    }
}

#[test]
fn test_rename_field_has_a_thin_accent_ring_and_a_steady_look() {
    for theme in all_themes() {
        let surfaces = Surfaces::of(&theme);
        let focused = rename_field_style(&theme, Status::Focused { is_hovered: false });
        assert_eq!(focused.border.color, surfaces.accent, "{theme}");
        assert!(focused.border.width > 0.0 && focused.border.width <= 1.0);
        // Hovering never changes the field, so it doesn't flicker
        for status in statuses() {
            assert_eq!(rename_field_style(&theme, status), focused, "{theme}");
        }
    }
}
