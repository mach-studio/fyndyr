use iced::keyboard::Modifiers;
use std::path::{Path, PathBuf};

/// What dropping items into a folder does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropAction {
    Move,
    Copy,
}

/// Returns whether a drop copies: always across file systems, otherwise only while the copy key is held.
pub fn drop_action(same_file_system: bool, copy_key_held: bool) -> DropAction {
    if same_file_system && !copy_key_held {
        DropAction::Move
    } else {
        DropAction::Copy
    }
}

/// Returns whether the copy key is held: Option on macOS, Ctrl elsewhere.
pub fn copy_key_held(modifiers: Modifiers) -> bool {
    if cfg!(target_os = "macos") {
        modifiers.alt()
    } else {
        modifiers.control()
    }
}

/// Returns the dragged paths that dropping into `folder` would change, or `None` if the drop should be ignored:
/// the folder is a dragged item or inside one, or everything is already in it.
/// Across file systems paths can't be compared, so all are returned.
pub fn paths_to_drop(
    dragged: &[PathBuf],
    folder: &Path,
    same_file_system: bool,
) -> Option<Vec<PathBuf>> {
    if !same_file_system {
        return (!dragged.is_empty()).then(|| dragged.to_vec());
    }
    if dragged.iter().any(|path| folder.starts_with(path)) {
        return None;
    }
    let paths: Vec<PathBuf> = dragged
        .iter()
        .filter(|path| path.parent() != Some(folder))
        .cloned()
        .collect();
    (!paths.is_empty()).then_some(paths)
}

/// What pressing an item does to the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressSelection {
    /// Selects only this item.
    Only,
    /// Selects from the anchor to this item.
    Range,
    /// Adds or removes this item.
    Toggle,
    /// Leaves the selection so it can be dragged; a click without a drag then selects only this item.
    KeepUntilRelease,
}

pub fn press_selection(is_selected: bool, modifiers: Modifiers) -> PressSelection {
    match (is_selected, modifiers.is_empty()) {
        (true, true) => PressSelection::KeepUntilRelease,
        (true, false) => PressSelection::Toggle,
        (false, true) => PressSelection::Only,
        (false, false) if modifiers.shift() => PressSelection::Range,
        (false, false) => PressSelection::Toggle,
    }
}

/// Returns where a dragged favorite goes when the pointer is at `y` over item `index` of `height`:
/// the top half inserts before it, the bottom half after it.
pub fn favorite_insert_index(index: usize, y: f32, height: f32) -> usize {
    if y < height / 2.0 {
        index
    } else {
        index + 1
    }
}

/// Moves the item at `from` to `insert_at`, a position in the original list (0 before the first, `len` after the last).
/// Returns where it ended up.
pub fn move_item<T>(items: &mut Vec<T>, from: usize, insert_at: usize) -> Option<usize> {
    if from >= items.len() {
        return None;
    }
    let item = items.remove(from);
    let to = if from < insert_at {
        insert_at - 1
    } else {
        insert_at
    }
    .min(items.len());
    items.insert(to, item);
    Some(to)
}

/// What a drop on a favorite does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FavoriteDrop {
    /// Adds or moves a favorite at this position.
    Insert(usize),
    /// Moves or copies into the favorite's folder.
    Into,
}

// The top and bottom quarters insert beside it when files could also go into its folder
const FAVORITE_EDGE: f32 = 0.25;

/// Returns where a drop at `y` over favorite `index` of `height` goes.
/// Files and folders go into it from the middle; anything else only inserts beside it.
pub fn favorite_drop(index: usize, y: f32, height: f32, into_folder: bool) -> FavoriteDrop {
    if !into_folder {
        FavoriteDrop::Insert(favorite_insert_index(index, y, height))
    } else if y < height * FAVORITE_EDGE {
        FavoriteDrop::Insert(index)
    } else if y > height * (1.0 - FAVORITE_EDGE) {
        FavoriteDrop::Insert(index + 1)
    } else {
        FavoriteDrop::Into
    }
}

/// Returns the favorites gap to keep open while a drag points into favorite `index`'s folder.
/// The gap right above it stays, since closing it would slide the favorite out from under the pointer.
pub fn favorite_gap_while_into(open_gap: Option<usize>, index: usize) -> Option<usize> {
    open_gap.filter(|&gap| gap == index)
}

// Edge distance that starts autoscroll, and the scroll per frame at the very edge
const AUTOSCROLL_EDGE: f32 = 24.0;
const AUTOSCROLL_MAX_STEP: f32 = 12.0;

/// Returns how far to scroll a list `height` tall each frame with the pointer at `y` while dragging;
/// toward the nearer edge, faster closer to it.
pub fn autoscroll_step(y: f32, height: f32) -> Option<f32> {
    if height <= 2.0 * AUTOSCROLL_EDGE {
        return None;
    }
    let speed = |depth: f32| AUTOSCROLL_MAX_STEP * (depth / AUTOSCROLL_EDGE).clamp(0.0, 1.0);
    if y < AUTOSCROLL_EDGE {
        Some(-speed(AUTOSCROLL_EDGE - y))
    } else if y > height - AUTOSCROLL_EDGE {
        Some(speed(y - (height - AUTOSCROLL_EDGE)))
    } else {
        None
    }
}
