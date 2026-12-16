use crate::services::sort::order::SortOrder;
use crate::services::sort::state::SortColumn;
use crate::ui::table::column::{ColumnWidthLimits, TableColumn};
use iced::alignment::Horizontal;
use std::fmt::{Display, Formatter, Result};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum EntriesSortColumn {
    #[default]
    Name,
    DateModified,
    Size,
    Kind,
}

impl TableColumn for EntriesSortColumn {
    const ALL: &'static [Self] = &[Self::Name, Self::DateModified, Self::Size, Self::Kind];

    fn width_limits(self) -> ColumnWidthLimits {
        match self {
            Self::Name => ColumnWidthLimits::new(700.0, 240.0, 1500.0),
            Self::DateModified => ColumnWidthLimits::new(160.0, 140.0, 300.0),
            Self::Size => ColumnWidthLimits::new(100.0, 80.0, 300.0),
            // Fits "Folder", "Document" or "Spreadsheet"; longer kinds end in an ellipsis
            Self::Kind => ColumnWidthLimits::new(100.0, 90.0, 300.0),
        }
    }

    fn align(self) -> Horizontal {
        match self {
            Self::Size => Horizontal::Right,
            _ => Horizontal::Left,
        }
    }
}

// Like Finder: newest and largest first
impl SortColumn for EntriesSortColumn {
    fn first_order(self) -> SortOrder {
        match self {
            Self::DateModified | Self::Size => SortOrder::Descending,
            _ => SortOrder::Ascending,
        }
    }
}

impl Display for EntriesSortColumn {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        f.write_str(match self {
            Self::Name => "Name",
            Self::DateModified => "Date Modified",
            Self::Size => "Size",
            Self::Kind => "Kind",
        })
    }
}
