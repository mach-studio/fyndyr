use fyndyr::app::message::*;
use fyndyr::app::model::*;
use fyndyr::app::settings::*;
use fyndyr::app::update::*;
use fyndyr::file_systems::entry::*;
use fyndyr::services::persistence::database::schema::*;
use fyndyr::services::sort::order::*;
use fyndyr::services::sort::state::*;
use fyndyr::ui::confirm_dialog::state::*;
use fyndyr::ui::context_menu::background::*;
use fyndyr::ui::context_menu::item::*;
use fyndyr::ui::context_menu::overlay::*;
use fyndyr::ui::context_menu::target::*;
use fyndyr::ui::icons::*;
use fyndyr::ui::path::list::sort_column::*;

/// Returns a window using an in-memory database.
fn model() -> Fyndyr {
    Fyndyr {
        schema: Schema::in_memory().unwrap(),
        ..Default::default()
    }
}

#[test]
fn test_confirm_empty_trash_is_on_by_default() {
    assert!(Settings::default().confirm_empty_trash);
    // Older settings.toml files without the setting ask too
    let old: Settings = toml::from_str("theme_name = \"Nord\"\n").unwrap();
    assert!(old.confirm_empty_trash);
    let off: Settings = toml::from_str("confirm_empty_trash = false\n").unwrap();
    assert!(!off.confirm_empty_trash);
}

#[test]
fn test_empty_trash_asks_first_and_cancel_leaves_it() {
    let mut model = model();
    model.trash_is_empty = false;
    let _ = update(&mut model, Message::EmptyTrash);

    let dialog = model.confirm_dialog.as_ref().expect("a confirmation");
    assert_eq!(
        dialog.title,
        "Are you sure you want to permanently erase the items in the Trash?"
    );
    assert_eq!(dialog.confirm_label, "Empty Trash");
    assert!(!dialog.destructive);
    assert!(dialog.confirms_on_return());
    assert!(matches!(dialog.action, ConfirmAction::EmptyTrash));

    assert!(!model.trash_is_empty);

    let _ = update(&mut model, Message::ConfirmDialogCancelled);
    assert!(model.confirm_dialog.is_none());
    assert!(!model.trash_is_empty);
}

#[test]
fn test_accepting_the_dialog_empties_the_trash() {
    assert!(matches!(
        ConfirmDialog::empty_trash().accept(),
        ConfirmAction::EmptyTrash
    ));
}

fn sort_by(items: &[ContextMenuItem]) -> (usize, &[ContextMenuItem]) {
    items
        .iter()
        .enumerate()
        .find_map(|(index, item)| match item {
            ContextMenuItem::SubMenu { label, items, .. } if label == "Sort By" => {
                Some((index, items.as_slice()))
            }
            _ => None,
        })
        .expect("a Sort By sub-menu")
}

#[test]
fn test_sort_by_lists_the_list_columns_and_checks_the_current_one() {
    let sort = SortState {
        column: EntriesSortColumn::Size,
        order: SortOrder::Descending,
    };
    let menu = background_context_menu(&FileSystemEntry::default(), &sort, false);
    let (_, items) = sort_by(&menu);
    let shown: Vec<_> = items
        .iter()
        .map(|item| match item {
            ContextMenuItem::Action {
                label,
                icon_unicode,
                ..
            } => (label.as_str(), *icon_unicode == Some(CHECK_ICON)),
            _ => panic!("only columns in Sort By"),
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("Name", false),
            ("Date Modified", false),
            ("Size", true),
            ("Kind", false)
        ]
    );
}

#[test]
fn test_sort_by_opens_beside_its_item_and_sorts_then_closes_the_menu() {
    let mut model = model();
    let _ = update(
        &mut model,
        Message::OpenContextMenu {
            target: ContextMenuTarget::Background(FileSystemEntry::default()),
        },
    );
    let (index, _) = sort_by(&model.context_menu_state.as_ref().unwrap().items);
    let _ = update(&mut model, Message::OpenContextSubMenu { index });
    let menu = model.context_menu_state.as_ref().unwrap();
    assert_eq!(menu.active_submenu, Some(index));
    // The sub-menu lines up with Sort By
    assert_eq!(
        submenu_offset(&menu.items, index),
        4.0 * MENU_ITEM_HEIGHT + 3.0 * MENU_SEPARATOR_HEIGHT
    );

    let _ = update(&mut model, Message::CloseContextSubMenu);
    assert_eq!(
        model.context_menu_state.as_ref().unwrap().active_submenu,
        None
    );

    let _ = update(
        &mut model,
        Message::SortEntriesBy {
            column: EntriesSortColumn::DateModified,
        },
    );
    assert!(model.context_menu_state.is_none());
    assert_eq!(
        model.sort_entry_state.column,
        EntriesSortColumn::DateModified
    );
    assert_eq!(model.sort_entry_state.order, SortOrder::Descending);
}
