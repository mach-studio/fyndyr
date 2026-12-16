//! Widths for the folder/Trash toolbar, including inline Search.
use crate::app::model::Fyndyr;

pub const MAX_SEARCH_WIDTH: f32 = 260.0;
pub const SECTION_WIDTH: f32 = 100.0;
pub const ACTION_GAP: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FolderToolbarLayout {
    pub left: f32,
    pub right: f32,
    pub search: f32,
}

pub fn folder_toolbar_layout(available: f32) -> FolderToolbarLayout {
    let available = if available.is_finite() {
        available.max(0.0)
    } else {
        0.0
    };
    const TITLE_MIN: f32 = 84.0;
    // Balances both rails when there is room; on small windows keeps controls usable, shrinks Search, and centers the title
    let balanced_search = (available - TITLE_MIN) / 2.0 - SECTION_WIDTH - ACTION_GAP;
    let search = if balanced_search >= 120.0 {
        balanced_search.min(MAX_SEARCH_WIDTH)
    } else {
        (available - SECTION_WIDTH * 2.0 - ACTION_GAP - TITLE_MIN).clamp(60.0, 120.0)
    };
    let right = SECTION_WIDTH + ACTION_GAP + search;
    let left = (available - right - TITLE_MIN).clamp(SECTION_WIDTH, right);
    FolderToolbarLayout {
        left,
        right,
        search,
    }
}

pub fn for_model(model: &Fyndyr) -> FolderToolbarLayout {
    folder_toolbar_layout(model.window_size.width - model.sidebar_width.layout_width() - 40.0)
}
