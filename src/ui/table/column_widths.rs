use crate::ui::table::column::TableColumn;

/// Current widths of a table's columns, plus the column being resized, if any.
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnWidths<C: TableColumn> {
    widths: Vec<f32>,
    resize: Option<ColumnResize<C>>,
    /// Table width when the widths were last sized by hand. `fitted` only takes back what the table
    /// has narrowed since, so chosen widths are drawn as chosen.
    sized_for: Option<f32>,
}

/// A column divider drag in progress.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ColumnResize<C> {
    column: C,
    start_x: f32,
    start_width: f32,
}

impl<C: TableColumn> Default for ColumnWidths<C> {
    fn default() -> Self {
        Self {
            widths: C::ALL.iter().map(|c| c.width_limits().default).collect(),
            resize: None,
            sized_for: None,
        }
    }
}

impl<C: TableColumn> ColumnWidths<C> {
    pub fn width(&self, column: C) -> f32 {
        self.widths[column.index()]
    }

    /// Sets a column's width, clamped to its limits.
    pub fn set_width(&mut self, column: C, width: f32) {
        self.widths[column.index()] = column.width_limits().clamp(width);
    }

    /// Returns these widths as drawn in a table `available` pixels wide, `overhead` of which is padding and dividers.
    /// When too narrow, the first column (Name) shrinks to its minimum before the last does. Stored widths are unchanged.
    pub fn fitted(&self, available: f32, overhead: f32) -> Self {
        let mut fitted = self.clone();
        let (Some(&first), Some(&last)) = (C::ALL.first(), C::ALL.last()) else {
            return fitted;
        };
        if C::ALL.len() < 2 || !available.is_finite() || available <= 0.0 {
            return fitted;
        }
        let fixed: f32 = C::ALL[..C::ALL.len() - 1]
            .iter()
            .map(|column| self.width(*column))
            .sum();
        let left_for_last = available - overhead - fixed;
        let mut short = last.width_limits().min - left_for_last;
        if let Some(sized_for) = self.sized_for {
            // Sized by hand: only takes back what the table has lost since
            short = short.min(sized_for - available);
        }
        if short > 0.0 {
            let first_min = first.width_limits().min;
            fitted.widths[first.index()] = (self.width(first) - short).max(first_min);
        }
        fitted
    }

    /// Returns every column's width, in display order.
    pub fn widths(&self) -> &[f32] {
        &self.widths
    }

    /// Sets widths in display order, each clamped to its limits. Missing widths keep theirs; extra or non-numeric ones are ignored.
    pub fn set_widths(&mut self, widths: &[f32]) {
        for (column, &width) in C::ALL.iter().zip(widths) {
            if width.is_finite() {
                self.set_width(*column, width);
            }
        }
    }

    /// Returns the table width when the widths were last sized by hand, or `None` if never.
    pub fn sized_for(&self) -> Option<f32> {
        self.sized_for
    }

    pub fn set_sized_for(&mut self, sized_for: Option<f32>) {
        self.sized_for = sized_for.filter(|width| width.is_finite() && *width > 0.0);
    }

    /// Starts a divider drag in a table drawn with `fitted(available, overhead)`.
    /// Stored widths become the drawn ones, so the drag starts from what's on screen.
    pub fn start_fitted_resize(&mut self, column: C, cursor_x: f32, available: f32, overhead: f32) {
        let drawn = self.fitted(available, overhead);
        self.widths = drawn.widths;
        if available.is_finite() && available > 0.0 {
            self.sized_for = Some(available);
        }
        self.start_resize(column, cursor_x);
    }

    /// Starts dragging the divider to the right of a column.
    pub fn start_resize(&mut self, column: C, cursor_x: f32) {
        self.resize = Some(ColumnResize {
            column,
            start_x: cursor_x,
            start_width: self.width(column),
        });
    }

    /// Follows the cursor while dragging a divider. Returns whether a resize is in progress.
    pub fn resize_to(&mut self, cursor_x: f32) -> bool {
        let Some(resize) = self.resize else {
            return false;
        };
        let delta = cursor_x - resize.start_x;
        self.set_width(resize.column, resize.start_width + delta);
        true
    }

    pub fn end_resize(&mut self) {
        self.resize = None;
    }

    pub fn is_resizing(&self) -> bool {
        self.resize.is_some()
    }
}
