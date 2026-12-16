use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::message_handlers::drop::{accepts_drop, dragged_items, list_is_drop_target};
use crate::ui::context_menu::target::ContextMenuTarget;
use crate::ui::fonts::text_font;
use crate::ui::hover::event::HoverEvent;
use crate::ui::hover::target::HoverTarget;
use crate::ui::icons::Icon;
use crate::ui::path::icon::size::TileMetrics;
use crate::ui::path::icon::text_page::{text_page, PageDetails};
use crate::ui::path::icon::thumbnail::thumbnail;
use crate::ui::search::results::relative_folder;
use crate::ui::shared::link_badge::with_link_badge;
use crate::ui::shared::rename_field::rename_field;
use crate::ui::styles::{
    icon_label_style, icon_tile_style, list_background_style, list_drop_target_style, TileState,
};
use crate::ui::surfaces::Surfaces;
use crate::ui::table::rows::{row_key, virtual_rows, ScrollWindow, ScrolledTable};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, mouse_area, row, scrollable, text};
use iced::{Element, Length, Theme, Widget};
use std::ops::Range;
use std::path::Path;

const GRID_SPACING: f32 = 4.0;
const GRID_PADDING: f32 = 8.0;

const ICON_LABEL_TEXT_SIZE: f32 = 12.0;
/// Room kept free on the right so the last column never sits under the scrollbar.
const SCROLLBAR_GUTTER: f32 = 12.0;
/// A search result's folder under its name is cut to one line.
const FOLDER_MAX_CHARS: usize = 36;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridLayout {
    pub columns: usize,
    pub item_width: f32,
}

pub fn icon_content(model: &Fyndyr) -> Element<'_, Message> {
    icon_grid(&model.file_system_entries, None, model)
}

/// Returns search results in the same grid, each name with its folder under it.
pub fn icon_search_results(model: &Fyndyr) -> Element<'_, Message> {
    icon_grid(&model.search.results, Some(&model.search.root), model)
}

fn icon_grid<'a>(
    entries: &'a [FileSystemEntry],
    search_root: Option<&'a Path>,
    model: &'a Fyndyr,
) -> Element<'a, Message> {
    let tile = model.icon_size.tile();
    let layout = calculate_grid_layout(
        icon_area_width(model),
        tile.min_item_width,
        GRID_SPACING,
        GRID_PADDING,
    );

    // Filters first, then splits into rows, so every full row has `columns` tiles
    let shown = shown_entries(
        entries,
        model.settings.show_hidden_files,
        model.settings.show_readonly_files,
    );

    let (scroll, id, table) = if search_root.is_some() {
        (
            &model.search.icon_scroll,
            &model.search.icon_results_id,
            ScrolledTable::IconSearchResults,
        )
    } else {
        (
            &model.icon_scroll,
            &model.icon_id,
            ScrolledTable::IconEntries,
        )
    };
    let count = shown.len().div_ceil(layout.columns);
    let rows = icon_rows(scroll, shown.len(), model);
    let (reported, height) = (*scroll, model.window_size.height);
    let pitch = tile.item_height + GRID_SPACING;

    let content = virtual_rows(count, rows, tile.item_height, GRID_SPACING, |index| {
        let start = index * layout.columns;
        let chunk = &shown[start..(start + layout.columns).min(shown.len())];
        // A row's identity includes every path, so reordered tiles don't inherit another file's mouse state
        let key = icon_row_key(chunk);
        let items: Vec<Element<'_, Message>> = chunk
            .iter()
            .map(|entry| build_icon_item(model, entry, search_root, layout.item_width, tile))
            .collect();
        let widget = row(items)
            .height(tile.item_height)
            .spacing(GRID_SPACING)
            .width(Length::Shrink)
            .align_y(Vertical::Top)
            .boxed();
        (key, widget)
    });

    let content = container(content).padding(GRID_PADDING).width(Length::Fill);

    let scroller = scrollable(content)
        .id(id.clone())
        .width(Length::Fill)
        .height(Length::Fill)
        .on_scroll(move |scroll| {
            let window = ScrollWindow::of(&scroll.viewport);
            // Tracks the actual offset even while overscan covers a wheel movement; ignores subpixel jitter to avoid redraw loops
            let moved = (window.scroll_y - reported.scroll_y).abs() >= 1.0;
            (moved || reported.needs_report(&window, count, pitch, height))
                .then_some(Message::TableScrolled { table, window })
        });

    let grid = mouse_area(scroller)
        .on_release(Message::ListReleased)
        .on_enter(Message::Hover {
            target: HoverTarget::List,
            event: HoverEvent::Enter,
        })
        .on_exit(Message::Hover {
            target: HoverTarget::List,
            event: HoverEvent::Exit,
        })
        .interaction(iced::mouse::Interaction::Pointer);

    let grid = if dragged_items(model).is_some() {
        grid.on_move(|point| Message::ListDragMoved { y: point.y })
    } else {
        grid
    };

    // Search results come from many folders, so empty space has no menu
    let grid = if search_root.is_none() {
        grid.on_right_press(Message::OpenContextMenu {
            target: ContextMenuTarget::Background(model.active_entry.clone()),
        })
    } else {
        grid
    };

    container(grid)
        .style(if list_is_drop_target(model) {
            list_drop_target_style
        } else {
            list_background_style
        })
        .boxed()
}

fn build_icon_item<'a>(
    model: &'a Fyndyr,
    entry: &'a FileSystemEntry,
    search_root: Option<&Path>,
    item_width: f32,
    tile: TileMetrics,
) -> Element<'a, Message> {
    let state = TileState {
        selected: model.selected_entries.contains(entry),
        hovered: model.entry_hover_path == Some(entry.path.clone()),
        drop_target: entry.is_dir()
            && model.hover_drop_folder.as_ref() == Some(&entry.path)
            && accepts_drop(&entry.path, model),
        dimmed: entry.is_hidden() || entry.is_readonly() || entry.is_broken_link(),
    };

    let filename = entry.name();

    let thumb_element: Element<'_, Message> = if entry.is_dir() {
        let icon = crate::ui::icons::entry_icon(
            entry,
            model.trash_is_empty,
            model.folder_is_known_empty(&entry.path),
        );
        let image = grid_icon(model, icon, tile);
        let surfaces = Surfaces::of(&model.settings.theme());
        with_link_badge(image, entry, tile.link_badge, surfaces.text, surfaces.list)
    } else if let Some(handle) = model.image_cache.get(&entry.path) {
        thumbnail(handle, tile.thumb_width, tile.thumb_height)
    } else if model.text_pages.contains(&entry.path) && !entry.is_symlink() {
        let extension = entry
            .path
            .extension()
            .map(|e| e.to_string_lossy())
            .unwrap_or_default();
        let details = PageDetails {
            extension: &extension,
            preview: model.page_texts.get(&entry.path).map(String::as_str),
        };
        let page = text_page(
            &model.icon_rasters,
            details,
            tile.thumb_width,
            tile.thumb_height,
            model.icon_rasters.scale(model.settings.scale_factor),
        );
        let surfaces = Surfaces::of(&model.settings.theme());
        with_link_badge(page, entry, tile.link_badge, surfaces.text, surfaces.list)
    } else if model.image_previews_failed.contains(&entry.path) {
        let icon = grid_icon(model, icon_for_preview_failure(&entry.kind()), tile);
        let surfaces = Surfaces::of(&model.settings.theme());
        with_link_badge(icon, entry, tile.link_badge, surfaces.text, surfaces.list)
    } else if entry.kind().is_image() && model.image_previews_requested.contains(&entry.path) {
        tracing::trace!("kind: {:?}  path: {:?})", entry.kind(), &entry.path);

        let icon = grid_icon(model, icon_for_preview_failure(&entry.kind()), tile);
        let surfaces = Surfaces::of(&model.settings.theme());
        with_link_badge(icon, entry, tile.link_badge, surfaces.text, surfaces.list)
    } else {
        let icon = grid_icon(model, entry.kind().icon(), tile);
        let surfaces = Surfaces::of(&model.settings.theme());
        with_link_badge(icon, entry, tile.link_badge, surfaces.text, surfaces.list)
    };

    let icon_container = container(thumb_element)
        .center_x(tile.thumb_width)
        .center_y(tile.thumb_height);

    let renaming = model
        .rename_state
        .as_ref()
        .filter(|rename| rename.target.is_path(&entry.path));

    let label: Element<'_, Message> = if let Some(rename) = renaming {
        rename_field(&rename.text, ICON_LABEL_TEXT_SIZE, text_font(model))
            .align_x(Horizontal::Center)
            .boxed()
    } else {
        let name = text(truncate_filename(&filename, 50))
            .size(ICON_LABEL_TEXT_SIZE)
            .width(Length::Fill)
            .align_x(Horizontal::Center)
            .wrapping(text::Wrapping::WordOrGlyph);
        match search_root.and_then(|root| relative_folder(entry, root)) {
            // The folder takes one dim line; its nearest part is kept
            Some(folder) => column![
                name,
                text(keep_end(&folder, FOLDER_MAX_CHARS))
                    .size(10)
                    .color(Surfaces::of(&model.settings.theme()).secondary_text)
                    .width(Length::Fill)
                    .align_x(Horizontal::Center)
                    .wrapping(text::Wrapping::None),
            ]
            .spacing(1)
            .boxed(),
            None => name.boxed(),
        }
    };

    let label_container = container(label)
        .height((tile.item_height - tile.thumb_height).max(0.0))
        .center_x(Length::Fill)
        .style({
            let focused = model.window_focused;
            move |theme: &Theme| icon_label_style(theme, state, focused)
        });

    let content = column![icon_container, label_container,]
        .width(Length::Fill)
        .align_x(Horizontal::Center);

    let tile = container(content)
        .height(Length::Fixed(tile.item_height))
        .clip(true)
        .center_x(Length::Fixed(item_width))
        .align_y(Vertical::Top)
        .style({
            let focused = model.window_focused;
            move |theme: &Theme| icon_tile_style(theme, state, focused)
        });

    mouse_area(tile)
        .on_double_click(Message::OpenEntry {
            entry: entry.clone(),
        })
        .on_press(Message::EntryPressed {
            entry: entry.clone(),
        })
        .on_release(Message::EntryReleased {
            entry: entry.clone(),
        })
        .on_right_press(Message::OpenContextMenu {
            target: ContextMenuTarget::Entry(entry.clone()),
        })
        .on_enter(Message::Hover {
            target: HoverTarget::Entry(entry.clone()),
            event: HoverEvent::Enter,
        })
        .on_exit(Message::Hover {
            target: HoverTarget::Entry(entry.clone()),
            event: HoverEvent::Exit,
        })
        .interaction(iced::mouse::Interaction::Pointer)
        .boxed()
}

/// Returns an icon in a tile's thumbnail slot, from its finished picture once ready (see `raster`).
fn grid_icon(model: &Fyndyr, icon: Icon, tile: TileMetrics) -> Element<'static, Message> {
    model.icon_rasters.view(
        icon,
        tile.thumb_width,
        tile.thumb_height,
        model.icon_rasters.scale(model.settings.scale_factor),
    )
}

fn icon_for_preview_failure(kind: &crate::file_systems::kind::Kind) -> crate::ui::icons::Icon {
    if kind.is_image() {
        crate::ui::icons::Icon::File
    } else {
        kind.icon()
    }
}

/// Returns the width the icon grid can use: the window minus the sidebar (resize handle included).
fn icon_area_width(model: &Fyndyr) -> f32 {
    (model.window_size.width - model.sidebar_width.layout_width()).max(0.0)
}

/// Returns how many icons fit across. Keyboard Up/Down step by this.
pub fn icon_columns(model: &Fyndyr) -> usize {
    let tile = model.icon_size.tile();
    calculate_grid_layout(
        icon_area_width(model),
        tile.min_item_width,
        GRID_SPACING,
        GRID_PADDING,
    )
    .columns
}

/// Returns the entries the icon view shows, following the hidden and read-only settings.
fn shown_entries(
    entries: &[FileSystemEntry],
    show_hidden: bool,
    show_readonly: bool,
) -> Vec<&FileSystemEntry> {
    entries
        .iter()
        .filter(|entry| show_hidden || !entry.is_hidden())
        .filter(|entry| show_readonly || !entry.is_readonly())
        .collect()
}

/// Fits as many tiles of at least `min_item_width` as fit, then widens them evenly to span the area.
fn calculate_grid_layout(
    area_width: f32,
    min_item_width: f32,
    spacing: f32,
    padding: f32,
) -> GridLayout {
    let usable = (area_width - padding * 2.0 - SCROLLBAR_GUTTER).max(0.0);

    let columns = ((usable + spacing) / (min_item_width + spacing))
        .floor()
        .max(1.0) as usize;

    let item_width = ((usable - spacing * (columns - 1) as f32) / columns as f32)
        .floor()
        .max(min_item_width);

    GridLayout {
        columns,
        item_width,
    }
}

/// Returns `text` cut to `max_chars`, keeping its end: "...Music/horn".
fn keep_end(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let kept: String = text
        .chars()
        .skip(count - max_chars.saturating_sub(3))
        .collect();
    format!("...{kept}")
}

fn truncate_filename(filename: &str, max_chars: usize) -> String {
    if filename.chars().count() <= max_chars {
        return filename.to_string();
    }

    let path = std::path::Path::new(filename);

    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(filename);

    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");

    let ext_part = if ext.is_empty() {
        "".to_string()
    } else {
        format!(".{}", ext)
    };

    let reserved = ext_part.chars().count() + 3;

    if max_chars <= reserved {
        return format!("...{}", ext_part);
    }

    let available = max_chars - reserved;

    // Keeps the end of the name visible
    let front = ((available as f32) * 0.80).floor() as usize;
    let back = available.saturating_sub(front);
    let chars: Vec<char> = stem.chars().collect();
    let start: String = chars.iter().take(front).collect();

    let end: String = if back > 0 {
        chars
            .iter()
            .skip(chars.len().saturating_sub(back))
            .collect()
    } else {
        String::new()
    };

    format!("{}...{}{}", start, end, ext_part)
}

/// Returns the grid rows built around the viewport; the range is in rows, not entries.
pub fn icon_rows(scroll: &ScrollWindow, count: usize, model: &Fyndyr) -> Range<usize> {
    scroll.rows(
        count.div_ceil(icon_columns(model)),
        model.icon_size.tile().item_height + GRID_SPACING,
        model.window_size.height,
    )
}

/// Returns the filtered entry indices in those rows. Selection uses the complete filtered collection.
pub fn icon_entry_range(scroll: &ScrollWindow, count: usize, model: &Fyndyr) -> Range<usize> {
    let columns = icon_columns(model);
    let rows = icon_rows(scroll, count, model);
    rows.start * columns..(rows.end * columns).min(count)
}

/// Returns the offset that keeps a keyboard target fully visible, using the rendered grid's row pitch and padding.
pub fn icon_reveal_offset(
    scroll: &ScrollWindow,
    index: usize,
    count: usize,
    model: &Fyndyr,
) -> (f32, f32) {
    if count == 0 {
        return (0.0, 0.0);
    }
    let columns = icon_columns(model);
    let rows = count.div_ceil(columns);
    let tile = model.icon_size.tile();
    let pitch = tile.item_height + GRID_SPACING;
    let height = if scroll.viewport_height > 0.0 {
        scroll.viewport_height
    } else {
        model.window_size.height
    };
    let total = rows as f32 * pitch - GRID_SPACING + 2.0 * GRID_PADDING;
    let max_scroll = (total - height).max(0.0);
    let top = GRID_PADDING + (index.min(count - 1) / columns) as f32 * pitch;
    let bottom = top + tile.item_height;
    let current = scroll.scroll_y.clamp(0.0, max_scroll);
    let target = if top < current {
        top
    } else if bottom > current + height {
        bottom - height
    } else {
        current
    };
    (target.clamp(0.0, max_scroll), max_scroll)
}

fn icon_row_key(entries: &[&FileSystemEntry]) -> u64 {
    row_key(entries.iter().map(|entry| &entry.path).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::path::icon::size::IconSize;
    use std::path::PathBuf;

    /// The tile width icon view always had, now Medium's.
    const MIN_ITEM_WIDTH: f32 = 240.0;

    fn entry(name: &str) -> FileSystemEntry {
        FileSystemEntry::new(PathBuf::from(format!("/home/kenny/{name}")), None)
    }

    fn row_lengths(entries: &[FileSystemEntry], show_hidden: bool, columns: usize) -> Vec<usize> {
        shown_entries(entries, show_hidden, true)
            .chunks(columns)
            .map(<[_]>::len)
            .collect()
    }

    #[test]
    fn row_identity_changes_when_a_member_moves_but_the_first_file_stays() {
        let a = entry("a");
        let b = entry("b");
        let c = entry("c");
        let before = icon_row_key(&[&a, &b, &c]);
        assert_eq!(before, icon_row_key(&[&a, &b, &c]));
        assert_ne!(before, icon_row_key(&[&a, &c, &b]));
        assert_ne!(before, icon_row_key(&[&a, &c]));
    }

    #[test]
    fn hidden_entries_do_not_leave_holes_in_rows() {
        // Dotfiles sorted among the visible folders
        let names = [
            ".cache",
            "Applications",
            "Computer",
            ".config",
            "Desktop",
            ".local",
            "Documents",
            "Downloads",
            "Library",
            "Movies",
            "Music",
            ".ssh",
            "Pictures",
            "Projects",
            ".zshrc",
            "Public",
        ];
        let entries: Vec<_> = names.iter().map(|n| entry(n)).collect();

        assert_eq!(row_lengths(&entries, false, 5), vec![5, 5, 1]);
        assert_eq!(row_lengths(&entries, true, 5), vec![5, 5, 5, 1]);
    }

    #[test]
    fn full_rows_fit_the_area() {
        for width in [300.0, 520.0, 800.0, 1024.0, 1440.0, 2560.0] {
            let layout = calculate_grid_layout(width, MIN_ITEM_WIDTH, GRID_SPACING, GRID_PADDING);
            let used = layout.columns as f32 * layout.item_width
                + (layout.columns - 1) as f32 * GRID_SPACING
                + GRID_PADDING * 2.0
                + SCROLLBAR_GUTTER;
            assert!(layout.item_width >= MIN_ITEM_WIDTH);
            if layout.columns > 1 {
                assert!(used <= width, "width {width}: {layout:?} needs {used}");
            }

            let more = (layout.columns + 1) as f32 * MIN_ITEM_WIDTH
                + layout.columns as f32 * GRID_SPACING
                + GRID_PADDING * 2.0
                + SCROLLBAR_GUTTER;
            assert!(more > width, "width {width}: room for another column");
        }
    }

    #[test]
    fn long_result_folders_keep_their_end() {
        assert_eq!(keep_end("Music/horn", 36), "Music/horn");
        let cut = keep_end("Projects/fyndyr/target/debug/build/out", 20);
        assert_eq!(cut, "...t/debug/build/out");
        assert_eq!(cut.chars().count(), 20);
    }

    #[test]
    fn failed_image_preview_uses_generic_file_icon() {
        let kind = crate::file_systems::kind::Kind::Image;

        assert_eq!(
            icon_for_preview_failure(&kind),
            crate::ui::icons::Icon::File
        );
    }

    #[test]
    fn failed_non_image_preview_keeps_semantic_icon() {
        let kind = crate::file_systems::kind::Kind::Pdf;

        assert_eq!(icon_for_preview_failure(&kind), crate::ui::icons::Icon::Pdf);
    }

    #[test]
    fn medium_is_the_tile_icon_view_always_had() {
        let tile = IconSize::Medium.tile();
        assert_eq!(tile.min_item_width, MIN_ITEM_WIDTH);
        assert_eq!(tile.item_height, 120.0);
        assert_eq!((tile.thumb_width, tile.thumb_height), (200.0, 80.0));
        assert_eq!((tile.folder_icon, tile.file_icon), (64.0, 48.0));
        assert_eq!(tile.link_badge, 16.0);
    }

    #[test]
    fn bigger_icons_fit_fewer_columns() {
        let columns = |size: IconSize| {
            calculate_grid_layout(
                1200.0,
                size.tile().min_item_width,
                GRID_SPACING,
                GRID_PADDING,
            )
            .columns
        };
        let all: Vec<usize> = IconSize::ALL.iter().map(|&s| columns(s)).collect();
        assert!(all.windows(2).all(|w| w[0] >= w[1]), "{all:?}");
        assert!(all[0] > all[4], "{all:?}");
    }

    #[test]
    fn narrow_area_still_has_one_column() {
        let layout = calculate_grid_layout(100.0, MIN_ITEM_WIDTH, GRID_SPACING, GRID_PADDING);
        assert_eq!(layout.columns, 1);
        assert_eq!(layout.item_width, MIN_ITEM_WIDTH);
    }
}
