use fyndyr::services::sort::order::*;
use fyndyr::services::sort::state::*;
use fyndyr::ui::network::sort_column::*;
use fyndyr::ui::path::list::sort_column::*;

#[test]
fn test_the_same_column_flips_its_direction() {
    let mut sort = SortState::<EntriesSortColumn>::default();
    sort.toggle(EntriesSortColumn::Name);
    assert_eq!(sort.order, SortOrder::Descending);
    sort.toggle(EntriesSortColumn::Name);
    assert_eq!(sort.order, SortOrder::Ascending);
}

#[test]
fn test_another_column_starts_in_its_first_direction() {
    let mut sort = SortState::<EntriesSortColumn>::default();
    sort.toggle(EntriesSortColumn::Name);
    assert_eq!(sort.order, SortOrder::Descending);

    sort.toggle(EntriesSortColumn::Kind);
    assert_eq!(sort.column, EntriesSortColumn::Kind);
    assert_eq!(sort.order, SortOrder::Ascending);

    sort.toggle(EntriesSortColumn::DateModified);
    assert_eq!(sort.order, SortOrder::Descending);
    sort.toggle(EntriesSortColumn::DateModified);
    assert_eq!(sort.order, SortOrder::Ascending);
    sort.toggle(EntriesSortColumn::Size);
    assert_eq!(sort.order, SortOrder::Descending);
}

#[test]
fn test_device_columns_start_ascending() {
    let mut sort = SortState::<DevicesSortColumn>::default();
    sort.toggle(DevicesSortColumn::Host);
    assert_eq!(sort.order, SortOrder::Descending);
    sort.toggle(DevicesSortColumn::Port);
    assert_eq!(sort.column, DevicesSortColumn::Port);
    assert_eq!(sort.order, SortOrder::Ascending);
}

#[test]
fn test_choosing_another_column_starts_it_in_its_first_direction() {
    let mut sort = SortState::<EntriesSortColumn>::default();
    assert!(sort.choose(EntriesSortColumn::Size));
    assert_eq!(sort.column, EntriesSortColumn::Size);
    assert_eq!(sort.order, SortOrder::Descending);
}

#[test]
fn test_choosing_the_column_sorted_by_keeps_its_direction() {
    let mut sort = SortState::<EntriesSortColumn>::default();
    sort.toggle(EntriesSortColumn::Name);
    assert_eq!(sort.order, SortOrder::Descending);
    // Unlike a heading click, Sort By › Name doesn't flip the direction
    assert!(!sort.choose(EntriesSortColumn::Name));
    assert_eq!(sort.order, SortOrder::Descending);
}
