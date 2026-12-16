use crate::services::sort::order::SortOrder;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SortState<T> {
    pub column: T,
    pub order: SortOrder,
}

impl<T: Default> Default for SortState<T> {
    fn default() -> Self {
        Self {
            column: T::default(),
            order: SortOrder::Ascending,
        }
    }
}

/// A column a table can be sorted by.
pub trait SortColumn: Copy + PartialEq {
    /// Returns the direction a column starts in when first sorted.
    fn first_order(self) -> SortOrder {
        SortOrder::Ascending
    }
}

impl<T: SortColumn> SortState<T> {
    /// Handles a heading click: the same column flips direction, another starts in its first direction.
    pub fn toggle(&mut self, column: T) {
        if self.column == column {
            self.order = self.order.reversed();
        } else {
            self.column = column;
            self.order = column.first_order();
        }
    }

    /// Handles a Sort By menu choice: another column starts in its first direction; the current one is unchanged.
    /// Returns whether anything changed.
    pub fn choose(&mut self, column: T) -> bool {
        if self.column == column {
            return false;
        }
        self.column = column;
        self.order = column.first_order();
        true
    }
}
