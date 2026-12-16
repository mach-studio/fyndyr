use crate::file_systems::entry::FileSystemEntry;
use crate::ui::table::rows::ScrollWindow;
use iced::widget::Id;
use std::path::PathBuf;

/// A column's width until it's resized.
pub const DEFAULT_COLUMN_WIDTH: f32 = 300.0;
/// Narrowest and widest a column can be dragged.
pub const MIN_COLUMN_WIDTH: f32 = 150.0;
pub const MAX_COLUMN_WIDTH: f32 = 600.0;

/// Returns the width of the column at `index`: the width last dragged at that position, or the default.
pub fn column_width_at(widths: &[f32], index: usize) -> f32 {
    widths
        .get(index)
        .copied()
        .filter(|w| w.is_finite())
        .map(|w| w.clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH))
        .unwrap_or(DEFAULT_COLUMN_WIDTH)
}

/// Remembers `width` for columns at `index`; earlier positions never resized keep the default.
pub fn remember_column_width(widths: &mut Vec<f32>, index: usize, width: f32) {
    if widths.len() <= index {
        widths.resize(index + 1, DEFAULT_COLUMN_WIDTH);
    }
    widths[index] = width.clamp(MIN_COLUMN_WIDTH, MAX_COLUMN_WIDTH);
}

#[derive(Clone, Debug)]
pub struct DirectoryColumn {
    pub path: PathBuf,
    pub entries: Vec<FileSystemEntry>,
    pub selected: Option<PathBuf>,
    pub width: f32,
    pub scroll_id: Id,
    pub scroll: ScrollWindow,
}

impl Default for DirectoryColumn {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            entries: Vec::new(),
            selected: None,
            width: DEFAULT_COLUMN_WIDTH,
            scroll_id: Id::unique(),
            scroll: ScrollWindow::default(),
        }
    }
}

/// Returns the horizontal viewport of the directory/preview strip.
#[derive(Clone, Debug)]
pub struct ColumnStrip {
    pub id: Id,
    pub offset: f32,
    pub viewport_width: f32,
}

impl Default for ColumnStrip {
    fn default() -> Self {
        Self {
            id: Id::unique(),
            offset: 0.0,
            viewport_width: 0.0,
        }
    }
}
