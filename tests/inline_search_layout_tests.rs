use fyndyr::ui::navigation::layout::{
    folder_toolbar_layout, ACTION_GAP, MAX_SEARCH_WIDTH, SECTION_WIDTH,
};

#[test]
fn inline_search_leaves_space_for_history_view_controls_and_the_title() {
    for available in [360.0, 420.0, 500.0, 640.0, 804.0, 836.0, 1000.0, 1220.0] {
        let layout = folder_toolbar_layout(available);
        assert!(layout.search >= 60.0 && layout.search <= MAX_SEARCH_WIDTH);
        assert!(layout.left >= SECTION_WIDTH);
        assert_eq!(layout.right, SECTION_WIDTH + ACTION_GAP + layout.search);
        assert!(
            available - layout.left - layout.right >= 83.9,
            "{available}: {layout:?}"
        );
    }
}

#[test]
fn wide_toolbars_keep_full_search_width_and_a_truly_centered_heading() {
    for available in [836.0, 1000.0, 1220.0] {
        let layout = folder_toolbar_layout(available);
        assert_eq!(layout.search, MAX_SEARCH_WIDTH);
        assert_eq!(layout.left, layout.right);
    }
}

#[test]
fn narrowing_the_window_reduces_search_width_without_nonfinite_sizes() {
    assert!(folder_toolbar_layout(420.0).search < folder_toolbar_layout(1220.0).search);
    for available in [f32::NAN, f32::INFINITY, -100.0, 0.0] {
        let layout = folder_toolbar_layout(available);
        assert!(layout.left.is_finite() && layout.right.is_finite() && layout.search.is_finite());
    }
}
