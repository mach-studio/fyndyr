use iced::widget::scrollable::Viewport;
use iced::widget::{keyed, Space};
use iced::{Element, Length, Widget};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

/// Range of rows in a long table that are visible or nearby; only these need widgets, the rest become empty space.
///
/// `row_pitch` is a row's height plus spacing. `overscan` extra rows are included above and below for smooth scrolling.
pub fn visible_rows(
    count: usize,
    row_pitch: f32,
    scroll_y: f32,
    viewport_height: f32,
    overscan: usize,
) -> Range<usize> {
    if count == 0 || row_pitch <= 0.0 {
        return 0..0;
    }

    let first = (scroll_y.max(0.0) / row_pitch) as usize;
    let shown = (viewport_height.max(0.0) / row_pitch).ceil() as usize + 1;

    let start = first.saturating_sub(overscan).min(count);
    let end = (first + shown + overscan).min(count);
    start..end
}

/// The long tables, which build only visible rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrolledTable {
    Entries,
    SearchResults,
    Devices,
    IconEntries,
    IconSearchResults,
}

/// How far a long table is scrolled, as its scrollable last reported.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollWindow {
    pub scroll_y: f32,
    pub viewport_height: f32,
}

impl ScrollWindow {
    pub fn of(viewport: &Viewport) -> Self {
        Self {
            scroll_y: viewport.absolute_offset().y,
            viewport_height: viewport.bounds.height,
        }
    }

    /// Returns the rows of `count` to build. Until the scrollable reports, the window height is used;
    /// scrolling past the end counts as the end.
    pub fn rows(&self, count: usize, row_pitch: f32, fallback_height: f32) -> Range<usize> {
        let viewport_height = if self.viewport_height > 0.0 {
            self.viewport_height
        } else {
            fallback_height
        };
        let max_scroll = (count as f32 * row_pitch - viewport_height).max(0.0);
        visible_rows(
            count,
            row_pitch,
            self.scroll_y.min(max_scroll),
            viewport_height,
            OVERSCAN_ROWS,
        )
    }

    /// Returns whether a scroll to `next` needs a rebuild: only when visible rows are no longer built or the height changed.
    /// Reporting every frame of a smooth scroll would rebuild needlessly and make iced warn about redraws.
    pub fn needs_report(
        &self,
        next: &ScrollWindow,
        count: usize,
        row_pitch: f32,
        fallback_height: f32,
    ) -> bool {
        if next.viewport_height != self.viewport_height {
            return true;
        }
        let built = self.rows(count, row_pitch, fallback_height);
        let max_scroll = (count as f32 * row_pitch - next.viewport_height).max(0.0);
        let in_view = visible_rows(
            count,
            row_pitch,
            next.scroll_y.min(max_scroll),
            next.viewport_height,
            0,
        );
        in_view.start < built.start || in_view.end > built.end
    }
}

// Rows built above and below the visible part, so fast scrolling stays smooth
const OVERSCAN_ROWS: usize = 10;

const SPACE_ABOVE: u64 = u64::MAX - 1;
const SPACE_BELOW: u64 = u64::MAX;

/// Returns a table body of `count` rows that builds only those in `rows`, with empty space for the rest.
/// `row` gives each row's key and widget; keys keep widget state with rows as they come and go.
pub fn virtual_rows<'a, Message: 'a>(
    count: usize,
    rows: Range<usize>,
    row_height: f32,
    spacing: f32,
    row: impl FnMut(usize) -> (u64, Element<'a, Message>),
) -> keyed::Column<u64, Element<'a, Message>> {
    let space = |rows: usize| {
        Space::new()
            .height(rows as f32 * (row_height + spacing) - spacing)
            .boxed()
    };

    let mut column = keyed::Column::with_capacity(rows.len() + 2)
        .width(Length::Fill)
        .spacing(spacing);
    if rows.start > 0 {
        column = column.push(SPACE_ABOVE, space(rows.start));
    }
    let end = rows.end;
    column = column.extend(rows.map(row));
    if end < count {
        column = column.push(SPACE_BELOW, space(count - end));
    }
    column
}

/// Returns a row's key, from what identifies it (a path, an address).
pub fn row_key(id: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    // Doesn't collide with the spacer keys
    hasher.finish() >> 1
}
