//! A text file's icon: a page with the start of the file on it.
//!
//! Every plain-text file (ASCII or UTF-8, see `is_plain_text`) gets this page in icon view, whatever its name.
//! Other files, and text files not yet read, show their kind's icon. The page is `text-page.svg`,
//! rasterized ahead like the other icons (see `raster`), with the first lines in tiny type and an extension badge.
//! Below a size where those would be smudges, the page is shown plain.

use crate::app::message::Message;
use crate::ui::icons::Icon;
use crate::ui::path::icon::raster::IconRasters;
use iced::font::Weight;
use iced::widget::{container, stack, text, Stack};
use iced::{border, Color, Element, Font, Length, Padding, Widget};

/// Lines of the file shown on the page.
const PREVIEW_LINES: usize = 12;
/// Characters of a line shown; the rest is cut.
const PREVIEW_COLUMNS: usize = 28;
/// Tabs are expanded to the next multiple of this many columns.
const TAB_WIDTH: usize = 4;
/// Share of control or replacement characters above which a preview isn't text.
const MAX_JUNK_PERCENT: usize = 10;
/// Pages shorter than this (logical pixels) have neither text nor badge.
const MIN_DETAIL_HEIGHT: f32 = 48.0;

// The page in text-page.svg (viewBox 400 x 512), as shares of the picture
const PAGE_ASPECT: f32 = 400.0 / 512.0;
const TEXT_LEFT: f32 = 66.0 / 400.0;
const TEXT_TOP: f32 = 124.0 / 512.0;
const TEXT_WIDTH: f32 = 268.0 / 400.0;
const TEXT_HEIGHT: f32 = 238.0 / 512.0;
const BADGE_LEFT: f32 = 62.0 / 400.0;
const BADGE_BOTTOM: f32 = 52.0 / 512.0;
/// Returns the preview's type size and line spacing, from the page's height.
const TEXT_SIZE: f32 = 0.032;
const LINE_HEIGHT: f32 = 1.2;
const BADGE_TEXT_SIZE: f32 = 0.085;
const BADGE_MIN_TEXT_SIZE: f32 = 5.0;
const BADGE_CHARS: usize = 4;

/// Bytes of a file's start that decide whether it is text.
const SNIFF_BYTES: usize = 2048;

/// Returns whether `start`, the first bytes of a file, is plain text: ASCII or UTF-8, with no NUL byte and not mostly control characters.
///
/// If `complete` is false, a character cut off at the end of `start` doesn't count against it.
pub fn is_plain_text(start: &[u8], complete: bool) -> bool {
    let start = &start[..start.len().min(SNIFF_BYTES)];
    if start.contains(&0) {
        return false;
    }
    let text = match std::str::from_utf8(start) {
        Ok(text) => text,
        Err(error) if !complete && error.error_len().is_none() => {
            match std::str::from_utf8(&start[..error.valid_up_to()]) {
                Ok(text) => text,
                Err(_) => return false,
            }
        }
        Err(_) => return false,
    };
    let (mut chars, mut junk) = (0usize, 0usize);
    for c in text.chars() {
        chars += 1;
        if c.is_control() && !c.is_whitespace() {
            junk += 1;
        }
    }
    junk * 100 <= chars * MAX_JUNK_PERCENT
}

/// What a text file's page shows besides the page itself.
#[derive(Debug, Clone, Copy)]
pub struct PageDetails<'a> {
    /// The file's extension, for the badge.
    pub extension: &'a str,
    /// The start of the file, from `preview_text`.
    pub preview: Option<&'a str>,
}

/// Returns the first lines of `text` for the page, tabs expanded, control characters dropped, each cut to the page's width.
/// Returns `None` if the text is blank or isn't text (a NUL, or mostly junk).
pub fn preview_text(text: &str) -> Option<String> {
    if text.trim().is_empty() || text.contains('\0') {
        return None;
    }
    let (mut chars, mut junk) = (0usize, 0usize);
    for c in text.chars() {
        chars += 1;
        if c == char::REPLACEMENT_CHARACTER || (c.is_control() && !c.is_whitespace()) {
            junk += 1;
        }
    }
    if junk * 100 > chars * MAX_JUNK_PERCENT {
        return None;
    }

    let lines: Vec<String> = text
        .lines()
        .skip_while(|line| line.trim().is_empty())
        .take(PREVIEW_LINES)
        .map(page_line)
        .collect();
    Some(lines.join("\n"))
}

/// Returns one line for the page.
fn page_line(line: &str) -> String {
    let mut out = String::new();
    let mut column = 0;
    for c in line.chars() {
        if column >= PREVIEW_COLUMNS {
            break;
        }
        match c {
            '\t' => {
                let next = (column / TAB_WIDTH + 1) * TAB_WIDTH;
                out.extend(std::iter::repeat_n(' ', next.min(PREVIEW_COLUMNS) - column));
                column = next;
            }
            c if c.is_control() => {}
            c => {
                out.push(c);
                column += 1;
            }
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// Layout of a page of a given height, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageLayout {
    pub width: f32,
    pub height: f32,
    /// The preview's area, from the page's top left corner.
    pub text_left: f32,
    pub text_top: f32,
    pub text_width: f32,
    pub text_height: f32,
    pub text_size: f32,
    /// Lines of the preview that fit the area.
    pub text_lines: usize,
    pub badge_size: f32,
}

impl PageLayout {
    /// Returns the layout of the page fitted into `slot` (width and height in pixels),
    /// or `None` if it is too small for text or a badge.
    pub fn of(slot_width: f32, slot_height: f32) -> Option<Self> {
        let height = slot_height.min(slot_width / PAGE_ASPECT);
        if height < MIN_DETAIL_HEIGHT {
            return None;
        }
        let width = height * PAGE_ASPECT;
        let text_size = height * TEXT_SIZE;
        let text_height = height * TEXT_HEIGHT;
        let text_lines = ((text_height / (text_size * LINE_HEIGHT)) as usize).min(PREVIEW_LINES);
        Some(Self {
            width,
            height,
            text_left: width * TEXT_LEFT,
            text_top: height * TEXT_TOP,
            text_width: width * TEXT_WIDTH,
            text_height,
            text_size,
            text_lines,
            badge_size: (height * BADGE_TEXT_SIZE).max(BADGE_MIN_TEXT_SIZE),
        })
    }
}

/// Returns a text file's icon in a slot of `width` by `height` (logical pixels).
pub fn text_page<'a>(
    rasters: &IconRasters,
    details: PageDetails<'_>,
    width: f32,
    height: f32,
    scale: f32,
) -> Element<'a, Message> {
    let page = rasters.view(Icon::TextPage, width, height, scale);
    let Some(layout) = PageLayout::of(width, height) else {
        return page;
    };

    let mut layers = Stack::new().width(layout.width).height(layout.height);
    if let Some(preview) = details.preview {
        let lines: Vec<&str> = preview.lines().take(layout.text_lines).collect();
        layers = layers.push(
            container(
                container(
                    text(lines.join("\n"))
                        .font(Font::MONOSPACE)
                        .size(layout.text_size)
                        .line_height(LINE_HEIGHT)
                        .color(PREVIEW_INK)
                        .wrapping(text::Wrapping::None),
                )
                .width(layout.text_width)
                .height(layout.text_height)
                .clip(true),
            )
            .padding(Padding::ZERO.top(layout.text_top).left(layout.text_left)),
        );
    }
    let label: String = details
        .extension
        .chars()
        .take(BADGE_CHARS)
        .flat_map(char::to_uppercase)
        .collect();
    if !label.is_empty() {
        layers = layers.push(
            container(
                container(
                    text(label)
                        .font(Font {
                            weight: Weight::Bold,
                            ..Font::DEFAULT
                        })
                        .size(layout.badge_size)
                        .line_height(1.0)
                        .color(Color::WHITE),
                )
                .padding([layout.badge_size * 0.25, layout.badge_size * 0.5])
                .style(move |_| container::Style {
                    background: Some(BADGE_COLOR.into()),
                    border: border::rounded(layout.badge_size),
                    ..Default::default()
                }),
            )
            .padding(
                Padding::ZERO
                    .left(layout.width * BADGE_LEFT)
                    .bottom(layout.height * BADGE_BOTTOM),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_bottom(Length::Fill),
        );
    }

    stack![
        page,
        container(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .center(Length::Fill)
    ]
    .width(width)
    .height(height)
    .boxed()
}

/// Preview text color: soft, so it reads as text.
const PREVIEW_INK: Color = Color {
    r: 0.22,
    g: 0.23,
    b: 0.26,
    a: 0.85,
};

/// Badge color: a soft gray.
const BADGE_COLOR: Color = Color {
    r: 0x6b as f32 / 255.0,
    g: 0x72 as f32 / 255.0,
    b: 0x80 as f32 / 255.0,
    a: 1.0,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_first_lines_only() {
        let text: String = (1..=40).map(|n| format!("line {n}\n")).collect();
        let preview = preview_text(&text).unwrap();
        let lines: Vec<&str> = preview.lines().collect();
        assert_eq!(lines.len(), PREVIEW_LINES);
        assert_eq!(lines[0], "line 1");
        assert_eq!(lines[PREVIEW_LINES - 1], format!("line {PREVIEW_LINES}"));
    }

    #[test]
    fn long_lines_are_cut_to_the_page() {
        let preview = preview_text(&"x".repeat(1_000_000)).unwrap();
        assert_eq!(preview.chars().count(), PREVIEW_COLUMNS);
        let wide = preview_text(&"é".repeat(100)).unwrap();
        assert_eq!(wide.chars().count(), PREVIEW_COLUMNS);
    }

    #[test]
    fn tabs_become_spaces_to_the_next_stop() {
        assert_eq!(preview_text("\tfn main()").unwrap(), "    fn main()");
        assert_eq!(preview_text("ab\tc").unwrap(), "ab  c");
        assert_eq!(preview_text("abcd\te").unwrap(), "abcd    e");

        let edge = format!("{}\t", "x".repeat(PREVIEW_COLUMNS - 1));
        assert!(preview_text(&format!("{edge}y")).unwrap().chars().count() <= PREVIEW_COLUMNS);
    }

    #[test]
    fn other_control_characters_are_dropped() {
        let text = format!("a\u{7}b\u{1b}[0mc\r\nd\n{}", "filler text\n".repeat(10));
        let preview = preview_text(&text).unwrap();
        assert!(preview.starts_with("ab[0mc\nd\nfiller text"));
    }

    #[test]
    fn leading_blank_lines_and_trailing_blanks_are_skipped() {
        assert_eq!(
            preview_text("\n  \n\nhello   \nworld\n").unwrap(),
            "hello\nworld"
        );
    }

    #[test]
    fn empty_and_blank_files_have_no_preview() {
        assert_eq!(preview_text(""), None);
        assert_eq!(preview_text("  \n\t\n"), None);
    }

    #[test]
    fn binary_files_have_no_preview() {
        assert_eq!(preview_text("MZ\0\0\u{3}\0\0\0"), None);

        let junk = "\u{fffd}".repeat(50);
        assert_eq!(preview_text(&format!("{junk}abc")), None);
        assert_eq!(preview_text(&"\u{1}\u{2}\u{3}ab".repeat(20)), None);
    }

    #[test]
    fn a_character_cut_at_the_end_of_the_read_is_still_text() {
        // A fixed-size read can split a character
        let text = format!("{}\u{fffd}", "text of a file\n".repeat(40));
        assert!(preview_text(&text).is_some());
    }

    #[test]
    fn small_pages_have_no_details() {
        assert_eq!(PageLayout::of(200.0, 40.0), None);
        assert_eq!(PageLayout::of(30.0, 80.0), None);
        assert!(PageLayout::of(200.0, 60.0).is_some());
    }

    #[test]
    fn the_preview_area_sits_on_the_page_at_every_size() {
        for slot_height in [60.0, 80.0, 120.0, 160.0, 256.0] {
            let page = PageLayout::of(slot_height * 2.5, slot_height).unwrap();
            assert!(page.text_left + page.text_width <= page.width);
            assert!(page.text_top + page.text_height <= page.height);
            assert!(page.text_lines >= 8, "{} lines", page.text_lines);
            assert!(page.text_lines <= PREVIEW_LINES);
            assert!(page.badge_size >= BADGE_MIN_TEXT_SIZE);
        }
    }

    #[test]
    fn a_narrow_slot_scales_the_page_down_to_fit() {
        let page = PageLayout::of(48.0, 200.0).unwrap();
        assert_eq!(page.width, 48.0);
        assert!((page.height - 48.0 / PAGE_ASPECT).abs() < 0.01);
    }

    #[test]
    fn ascii_and_utf8_text_is_plain_text() {
        assert!(is_plain_text(b"fn main() {}\n", true));
        assert!(is_plain_text(
            "caf\u{e9} \u{2014} \u{65e5}\u{672c}\u{8a9e}\n".as_bytes(),
            true
        ));
        assert!(is_plain_text(b"tabs\tand\r\nlines\n", true));
        assert!(is_plain_text(b"", true));
    }

    #[test]
    fn binary_and_invalid_utf8_are_not_plain_text() {
        assert!(!is_plain_text(b"\x89PNG\r\n\x1a\n\0\0", true));
        assert!(!is_plain_text(b"PK\x03\x04", true));

        assert!(!is_plain_text(b"caf\xe9", true));
        assert!(!is_plain_text(&[1, 2, 3, b'a', 4, 5], true));
    }

    #[test]
    fn a_character_cut_by_the_prefix_still_counts_as_text() {
        let mut prefix = "a".repeat(SNIFF_BYTES - 1).into_bytes();
        prefix.extend_from_slice(&"\u{e9}".as_bytes()[..1]);
        assert!(is_plain_text(&prefix, false));
        assert!(!is_plain_text(&prefix, true));
    }
}
