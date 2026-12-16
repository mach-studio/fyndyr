use crate::services::sort::state::SortColumn;
use crate::ui::table::column::{ColumnWidthLimits, TableColumn};
use std::fmt::{Display, Formatter, Result};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DevicesSortColumn {
    #[default]
    Host,
    IPv4,
    Port,
    FullName,
}

impl TableColumn for DevicesSortColumn {
    const ALL: &'static [Self] = &[Self::Host, Self::IPv4, Self::Port, Self::FullName];

    fn width_limits(self) -> ColumnWidthLimits {
        match self {
            Self::Host => ColumnWidthLimits::new(250.0, 140.0, 1200.0),
            Self::IPv4 => ColumnWidthLimits::new(130.0, 80.0, 400.0),
            Self::Port => ColumnWidthLimits::new(70.0, 50.0, 200.0),
            Self::FullName => ColumnWidthLimits::new(800.0, 400.0, 1200.0),
        }
    }
}

impl SortColumn for DevicesSortColumn {}

impl Display for DevicesSortColumn {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        f.write_str(match self {
            Self::Host => "Host",
            Self::IPv4 => "IPv4",
            Self::Port => "Port",
            Self::FullName => "Full Name",
        })
    }
}
