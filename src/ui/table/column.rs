use iced::alignment::Horizontal;
use std::fmt::Display;

/// Default, minimum and maximum width of a resizable table column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnWidthLimits {
    pub default: f32,
    pub min: f32,
    pub max: f32,
}

impl ColumnWidthLimits {
    pub const fn new(default: f32, min: f32, max: f32) -> Self {
        Self { default, min, max }
    }

    pub fn clamp(&self, width: f32) -> f32 {
        width.clamp(self.min, self.max)
    }
}

/// A column of a table view with resizable columns, titled by its `Display` text.
pub trait TableColumn: Copy + Eq + Display + 'static {
    /// Every column, in display order.
    const ALL: &'static [Self];

    fn width_limits(self) -> ColumnWidthLimits;

    /// Returns the alignment of the column's heading title.
    fn align(self) -> Horizontal {
        Horizontal::Left
    }

    /// Returns the column's position in `ALL`.
    fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|column| *column == self)
            .expect("TableColumn::ALL must contain every column")
    }
}
