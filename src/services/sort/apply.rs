use crate::file_systems::entry::FileSystemEntry;
use crate::hosts::network_device::NetworkDevice;
use crate::services::sort::order::SortOrder;
use crate::services::sort::state::SortState;
use crate::ui::network::sort_column::DevicesSortColumn;
use crate::ui::path::list::sort_column::EntriesSortColumn;
use std::cmp::Ordering;

/// Sorts the network devices in place.
pub fn sort_network_devices(devices: &mut [NetworkDevice], state: &SortState<DevicesSortColumn>) {
    tracing::trace!("sorting {:?}", state);

    devices.sort_by(|a, b| {
        let ord = match state.column {
            DevicesSortColumn::Host => a
                .name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase()),
            DevicesSortColumn::IPv4 => a.ip.cmp(&b.ip),
            DevicesSortColumn::Port => a.port.cmp(&b.port),
            DevicesSortColumn::FullName => a
                .fullname()
                .to_ascii_lowercase()
                .cmp(&b.fullname().to_ascii_lowercase()),
        };

        state.order.apply(ord)
    });
}

/// Sorts file system entries in place according to the sort state.
pub fn sort_file_system_entries(
    entries: &mut [FileSystemEntry],
    state: &SortState<EntriesSortColumn>,
) {
    tracing::trace!("sorting {:?}", state);

    entries.sort_by(|a, b| compare_siblings(a, b, state.column, state.order));
}

fn compare_siblings(
    a: &FileSystemEntry,
    b: &FileSystemEntry,
    column: EntriesSortColumn,
    order: SortOrder,
) -> Ordering {
    // Directories first, regardless of direction
    let dir_order = a.is_dir().cmp(&b.is_dir()).reverse();

    dir_order.then_with(|| {
        let ord = match column {
            EntriesSortColumn::Name => a
                .name()
                .to_ascii_lowercase()
                .cmp(&b.name().to_ascii_lowercase()),
            EntriesSortColumn::DateModified => a.modified().cmp(&b.modified()),
            EntriesSortColumn::Size => a.size().cmp(&b.size()),
            EntriesSortColumn::Kind => a.kind().to_string().cmp(&b.kind().to_string()),
        };

        order.apply(ord)
    })
}
