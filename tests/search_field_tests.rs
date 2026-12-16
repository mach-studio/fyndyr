use fyndyr::services::search::query::*;
use fyndyr::ui::search::state::*;

#[test]
fn test_a_chosen_search_is_active_without_opening_the_field() {
    let mut search = SearchState::default();
    assert!(!search.is_active());
    search.edit("beach".to_string());
    assert!(search.choose(SearchMode::Name));
    assert!(search.is_active());
}

#[test]
fn test_clearing_returns_to_the_folder_and_empties_the_text() {
    let mut search = SearchState::default();
    search.edit("beach".to_string());
    search.choose(SearchMode::Name);
    search.close();
    assert!(search.text.is_empty());
    assert!(!search.is_active());
}
