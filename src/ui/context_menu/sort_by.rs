use crate::app::message::Message;
use crate::services::sort::state::SortState;
use crate::ui::context_menu::item::ContextMenuItem;
use crate::ui::icons::{CHECK_ICON, SORT_ICON};
use crate::ui::path::list::sort_column::EntriesSortColumn;
use crate::ui::table::column::TableColumn;

/// Returns the Sort By › sub-menu of list view columns, with the current one checked.
pub fn sort_by_submenu(sort: &SortState<EntriesSortColumn>) -> ContextMenuItem {
    ContextMenuItem::SubMenu {
        label: "Sort By".to_string(),
        icon_unicode: Some(SORT_ICON),
        items: EntriesSortColumn::ALL
            .iter()
            .map(|&column| ContextMenuItem::Action {
                label: column.to_string(),
                action: Box::new(Message::SortEntriesBy { column }),
                icon_unicode: (sort.column == column).then_some(CHECK_ICON),
                enabled: true,
            })
            .collect(),
        enabled: true,
    }
}
