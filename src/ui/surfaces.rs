use crate::ui::colors::FyndyrColor;
use iced::theme::palette::{Pair, Swatch};
use iced::{Color, Theme};

// Toolbar shade between the list and the stripes, tuned so Fyndyr Dark resembles Finder
const TOOLBAR_AMOUNT: f32 = 0.03;

const BACKDROP_ALPHA: f32 = 0.5;

const DROP_TARGET_ALPHA: f32 = 0.35;

const ERROR_BANNER_ALPHA: f32 = 0.12;

const SECONDARY_TEXT_AMOUNT: f32 = 0.3;
const SECTION_TEXT_AMOUNT: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surfaces {
    /// File list background.
    pub list: Color,
    /// Every other row of the file list.
    pub stripe: Color,
    /// Toolbar and column headings.
    pub toolbar: Color,
    /// Sidebar, the same as the stripes.
    pub sidebar: Color,
    pub sidebar_selection: Color,
    /// Behind selected files, and the text on it.
    pub selection: Color,
    pub selection_text: Color,
    /// Line under the column headings.
    pub separator: Color,
    /// Dividers between the column headings.
    pub column_divider: Color,
    pub text: Color,
    /// The strongest text: white on dark themes, black on light ones.
    pub emphasis: Color,
    /// Dates, sizes, kinds and column headings.
    pub secondary_text: Color,
    /// Sidebar section titles, hidden and read-only files.
    pub section_text: Color,
    /// Toasts, progress panels and dialogs.
    pub popup: Color,
    pub popup_border: Color,
    /// Dims the window behind a dialog or menu.
    pub backdrop: Color,
    /// Progress bars.
    pub accent: Color,
    /// Behind a folder that dragged items would be dropped into.
    pub drop_target: Color,
    /// Error marks.
    pub danger: Color,
    /// Behind an error message in a dialog.
    pub error_banner: Color,
}

impl Surfaces {
    pub fn of(theme: &Theme) -> Self {
        let shades = theme.palette().background;
        let background = shades.base.color;
        let text = shades.base.text;
        let toward_text = |amount| blend(background, text, amount);
        let toward_background = |amount| blend(text, background, amount);
        let primary = fyndyr_accent(theme).base;

        Self {
            list: background,
            stripe: shades.weakest.color,
            toolbar: toward_text(TOOLBAR_AMOUNT),
            sidebar: shades.weakest.color,
            sidebar_selection: shades.strong.color,
            selection: primary.color,
            selection_text: primary.text,
            separator: shades.neutral.color,
            column_divider: shades.stronger.color,
            text,
            emphasis: if theme.palette().is_dark {
                Color::WHITE
            } else {
                Color::BLACK
            },
            secondary_text: toward_background(SECONDARY_TEXT_AMOUNT),
            section_text: toward_background(SECTION_TEXT_AMOUNT),
            popup: shades.weaker.color,
            popup_border: shades.strongest.color,
            backdrop: Color::BLACK.scale_alpha(BACKDROP_ALPHA),
            accent: primary.color,
            drop_target: Color {
                a: DROP_TARGET_ALPHA,
                ..primary.color
            },
            danger: theme.palette().danger.base.color,
            error_banner: Color {
                a: ERROR_BANNER_ALPHA,
                ..theme.palette().danger.base.color
            },
        }
    }
}

/// Returns Fyndyr's accent, Fyndyr blue shaded against the theme background like iced's primary, with white text.
pub fn fyndyr_accent(theme: &Theme) -> Swatch {
    let background = theme.palette().background.base;
    let swatch = Swatch::generate(FyndyrColor::FYNDYR_BLUE, background.color, background.text);
    let white = |pair: Pair| Pair {
        text: FyndyrColor::WHITE,
        ..pair
    };
    Swatch {
        base: white(swatch.base),
        strong: white(swatch.strong),
        weak: swatch.weak,
    }
}

/// Returns the file and volume selection colors. Focused windows use Fyndyr blue with white text;
/// unfocused ones use the neutral sidebar pill, so blue marks the window with the keyboard.
pub fn selection_colors(theme: &Theme, focused: bool) -> (Color, Color) {
    let surfaces = Surfaces::of(theme);
    if focused {
        (surfaces.selection, surfaces.selection_text)
    } else {
        (surfaces.sidebar_selection, surfaces.text)
    }
}

/// Blends two colors in sRGB, so equal amounts look like equal steps.
pub fn blend(from: Color, to: Color, amount: f32) -> Color {
    let amount = amount.clamp(0.0, 1.0);
    let lerp = |a: f32, b: f32| a + (b - a) * amount;
    Color {
        r: lerp(from.r, to.r),
        g: lerp(from.g, to.g),
        b: lerp(from.b, to.b),
        a: lerp(from.a, to.a),
    }
}
