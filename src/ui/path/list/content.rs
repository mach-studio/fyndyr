use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::message_handlers::drop::{accepts_drop, dragged_items, list_is_drop_target};
use crate::ui::colors::FyndyrColor;
use crate::ui::context_menu::target::ContextMenuTarget;
use crate::ui::fonts::{text_font, ICON_FONT};
use crate::ui::hover::event::HoverEvent;
use crate::ui::hover::target::HoverTarget;
use crate::ui::icons::{COLLAPSED_ICON, EXPANDED_ICON, FOLDER_ICON};
use crate::ui::path::list::sort_column::EntriesSortColumn;
use crate::ui::search::results::relative_folder;
use crate::ui::shared::link_badge::with_link_badge;
use crate::ui::shared::rename_field::rename_field;
use crate::ui::styles::{list_background_style, list_drop_target_style, tree_triangle_style};
use crate::ui::surfaces::{selection_colors, Surfaces};
use crate::ui::table::column::TableColumn;
use crate::ui::table::column_widths::ColumnWidths;
use crate::ui::table::rows::{row_key, virtual_rows, ScrollWindow, ScrolledTable};
use crate::ui::table::widgets::{
    heading_separator, stripe, table_heading, table_overhead, table_row, table_row_frame,
};
use crate::utils::{format_date, format_size};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::text::{Ellipsis, Wrapping};
use iced::widget::{button, column, container, mouse_area, row, scrollable, text};
use iced::{Color, Element, Font, Length, Padding, Widget};
use std::ops::Range;
use std::path::Path;

const EXPAND_COLLAPSE_ICON_WIDTH: f32 = 12.0;
const INDENT_PER_LEVEL: f32 = 26.0;

const ROW_HEIGHT: f32 = 25.0;
const ROW_SPACING: f32 = 1.0;
/// Returns the list view, like Finder's.
const ROW_TEXT_SIZE: f32 = 13.0;

// Lines the Name heading up with the file name, past the tree triangle and icon
const NAME_HEADING_INSET: f32 = 30.0;

pub fn list_content(model: &Fyndyr) -> Element<'_, Message> {
    list_table(&model.file_system_entries, None, model)
}

/// Returns search results as a flat list, each name followed by its folder relative to the search root.
pub fn search_results_content(model: &Fyndyr) -> Element<'_, Message> {
    list_table(&model.search.results, Some(&model.search.root), model)
}

fn list_table<'a>(
    entries: &'a [FileSystemEntry],
    search_root: Option<&'a Path>,
    model: &'a Fyndyr,
) -> Element<'a, Message> {
    column![
        main_heading(model),
        main_content(entries, search_root, model),
    ]
    .width(Length::Fill)
    .boxed()
}

/// Returns the list's column widths fitted to the window; Name gives up width first.
pub fn list_column_widths(model: &Fyndyr) -> ColumnWidths<EntriesSortColumn> {
    model
        .list_column_widths
        .fitted(list_table_width(model), list_table_overhead())
}

/// Returns the width the list table is drawn in: the window minus the sidebar.
pub fn list_table_width(model: &Fyndyr) -> f32 {
    (model.window_size.width - model.sidebar_width.layout_width()).max(0.0)
}

/// Width the list table uses besides its columns (see `table_overhead`).
pub fn list_table_overhead() -> f32 {
    table_overhead(EntriesSortColumn::ALL.len())
}

fn main_heading(model: &Fyndyr) -> Element<'_, Message> {
    column![
        table_heading(
            &list_column_widths(model),
            &model.sort_entry_state,
            NAME_HEADING_INSET,
            |column| Message::SortEntries { column },
            |column| Message::StartListColumnResize { column },
            model,
        ),
        heading_separator(),
    ]
    .boxed()
}

/// What every row of the table needs, computed once per frame.
struct Look<'a> {
    model: &'a Fyndyr,
    search_root: Option<&'a Path>,
    surfaces: Surfaces,
    font: Font,
    /// The column widths as drawn (see `list_column_widths`).
    widths: ColumnWidths<EntriesSortColumn>,
}

/// How one row is drawn.
struct RowState {
    selected: bool,
    hovered: bool,
    /// A folder that dragged items would drop into.
    drop_target: bool,
}

impl Look<'_> {
    fn row_state(&self, entry: &FileSystemEntry) -> RowState {
        let model = self.model;
        RowState {
            selected: model.selected_entries.contains(entry),
            hovered: model.entry_hover_path.as_deref() == Some(entry.path.as_path()),
            drop_target: entry.is_dir()
                && model.hover_drop_folder.as_deref() == Some(entry.path.as_path())
                && accepts_drop(&entry.path, model),
        }
    }

    fn text_color(&self, entry: &FileSystemEntry, state: &RowState) -> Color {
        if state.selected {
            selection_colors(&self.model.settings.theme(), self.model.window_focused).1
        } else if state.hovered {
            self.surfaces.emphasis
        } else if entry.is_hidden() || entry.is_readonly() || entry.is_broken_link() {
            self.surfaces.section_text
        } else {
            self.surfaces.text
        }
    }

    /// Dates, sizes and kinds are dimmer than names, like Finder's.
    fn secondary_text_color(&self, entry: &FileSystemEntry, state: &RowState) -> Color {
        match self.text_color(entry, state) {
            color if color == self.surfaces.text => self.surfaces.secondary_text,
            color => color,
        }
    }

    fn icon_color(&self, entry: &FileSystemEntry, state: &RowState) -> Color {
        let color = if entry.is_dir() {
            FyndyrColor::FOLDER_BLUE
        } else if state.selected {
            selection_colors(&self.model.settings.theme(), self.model.window_focused).1
        } else if state.hovered {
            self.surfaces.emphasis
        } else {
            self.surfaces.text
        };
        if entry.is_readonly() || entry.is_broken_link() {
            color.scale_alpha(4.4)
        } else if entry.is_hidden() {
            color.scale_alpha(7.7)
        } else {
            color
        }
    }

    /// Returns a row's icon, marked if the item is a symbolic link.
    fn icon<'e>(
        &self,
        icon: Element<'e, Message>,
        entry: &FileSystemEntry,
    ) -> Element<'e, Message> {
        with_link_badge(icon, entry, 8.0, self.surfaces.text, self.surfaces.list)
    }

    fn background(&self, index: usize, state: &RowState) -> Option<Color> {
        if state.selected {
            Some(selection_colors(&self.model.settings.theme(), self.model.window_focused).0)
        } else if state.drop_target {
            Some(self.surfaces.drop_target)
        } else {
            stripe(index, &self.surfaces)
        }
    }
}

/// Returns the items the list shows: hidden and read-only ones only when enabled.
pub fn shown_entries<'a>(
    entries: &'a [FileSystemEntry],
    model: &Fyndyr,
) -> Vec<&'a FileSystemEntry> {
    entries
        .iter()
        .filter(|entry| model.settings.show_hidden_files || !entry.is_hidden())
        .filter(|entry| model.settings.show_readonly_files || !entry.is_readonly())
        .collect()
}

/// Returns the rows of a list of `count` items that are built when scrolled to `scroll`.
pub fn list_rows(scroll: &ScrollWindow, count: usize, model: &Fyndyr) -> Range<usize> {
    scroll.rows(count, ROW_HEIGHT + ROW_SPACING, model.window_size.height)
}

fn main_content<'a>(
    entries: &'a [FileSystemEntry],
    search_root: Option<&'a Path>,
    model: &'a Fyndyr,
) -> Element<'a, Message> {
    let look = Look {
        model,
        search_root,
        surfaces: Surfaces::of(&model.settings.theme()),
        font: text_font(model),
        widths: list_column_widths(model),
    };

    let shown = shown_entries(entries, model);

    // Only builds the visible rows
    let (scroll, id) = match search_root {
        Some(_) => (&model.search.scroll, &model.search.results_id),
        None => (&model.list_scroll, &model.list_id),
    };
    let rows = list_rows(scroll, shown.len(), model);
    let (reported, count, height) = (*scroll, shown.len(), model.window_size.height);
    // Depths are counted from the folder shown
    let root = model.active_entry.path.as_path();

    let content = virtual_rows(shown.len(), rows, ROW_HEIGHT, ROW_SPACING, |index| {
        let entry = shown[index];
        (row_key(&entry.path), entry_row(entry, index, root, &look))
    });

    let table = if search_root.is_some() {
        ScrolledTable::SearchResults
    } else {
        ScrolledTable::Entries
    };
    let list = scrollable(content)
        .id(id.clone())
        .width(Length::Fill)
        .height(Length::Fill)
        .on_scroll(move |scroll| {
            let window = ScrollWindow::of(&scroll.viewport);
            reported
                .needs_report(&window, count, ROW_HEIGHT + ROW_SPACING, height)
                .then_some(Message::TableScrolled { table, window })
        });

    let mut list = mouse_area(list)
        .on_release(Message::ListReleased)
        .on_enter(Message::Hover {
            target: HoverTarget::List,
            event: HoverEvent::Enter,
        })
        .on_exit(Message::Hover {
            target: HoverTarget::List,
            event: HoverEvent::Exit,
        });
    if dragged_items(model).is_some() {
        list = list.on_move(|point| Message::ListDragMoved { y: point.y });
    }

    // Right-clicking empty space below the rows opens the folder menu; search results have none
    if search_root.is_none() {
        list = list.on_right_press(Message::OpenContextMenu {
            target: ContextMenuTarget::Background(model.active_entry.clone()),
        });
    }

    container(list)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(if list_is_drop_target(model) {
            list_drop_target_style
        } else {
            list_background_style
        })
        .boxed()
}

fn entry_row<'a>(
    entry: &'a FileSystemEntry,
    index: usize,
    root: &Path,
    look: &Look<'a>,
) -> Element<'a, Message> {
    let state = look.row_state(entry);
    let data_row = table_row(
        &look.widths,
        [
            render_name_cell(entry, root, &state, look),
            render_date_cell(entry, &state, look),
            render_size_cell(entry, &state, look),
            render_kind_cell(entry, &state, look),
        ],
    )
    .height(ROW_HEIGHT);

    mouse_area(table_row_frame(
        data_row.boxed(),
        look.background(index, &state),
        Some(look.text_color(entry, &state)),
    ))
    .on_press(Message::EntryPressed {
        entry: entry.clone(),
    })
    .on_release(Message::EntryReleased {
        entry: entry.clone(),
    })
    .on_double_click(Message::OpenEntry {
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

/// Returns a name cell, indented by tree level.
/// Search results aren't a tree: no indent or triangle, and the entry's folder is shown after its name.
fn render_name_cell<'a>(
    entry: &'a FileSystemEntry,
    root: &Path,
    state: &RowState,
    look: &Look<'a>,
) -> Element<'a, Message> {
    let (model, search_root) = (look.model, look.search_root);
    let expand_icon = if entry.is_real_dir() && entry.is_expanded(model) {
        EXPANDED_ICON
    } else {
        COLLAPSED_ICON
    };
    let expand_color = look.surfaces.secondary_text;

    let indent = match search_root {
        Some(_) => 0.0,
        None => INDENT_PER_LEVEL * entry.depth_below(root) as f32,
    };

    // Links to folders open like folders but aren't expanded (see `toggle_expanded`)
    let expand_button = if entry.is_real_dir() && search_root.is_none() {
        button(
            text(expand_icon)
                .font(ICON_FONT)
                .color(expand_color)
                .width(EXPAND_COLLAPSE_ICON_WIDTH)
                .align_x(Horizontal::Left)
                .align_y(Vertical::Center),
        )
        .on_press(Message::ToggleExpanded {
            entry: entry.clone(),
        })
        .style(tree_triangle_style)
        .padding(Padding::new(0.0))
    } else {
        button(
            text(COLLAPSED_ICON)
                .font(ICON_FONT)
                .color(FyndyrColor::TRANSPARENT)
                .width(EXPAND_COLLAPSE_ICON_WIDTH)
                .align_x(Horizontal::Left)
                .align_y(Vertical::Center),
        )
        .style(tree_triangle_style)
        .padding(Padding::new(0.0))
    };

    let renaming = model
        .rename_state
        .as_ref()
        .filter(|rename| rename.target.is_path(&entry.path));

    let name: Element<'_, Message> = if let Some(rename) = renaming {
        rename_field(&rename.text, ROW_TEXT_SIZE, look.font).boxed()
    } else {
        text(entry.name())
            .font(look.font)
            .size(ROW_TEXT_SIZE)
            .width(if search_root.is_some() {
                Length::Shrink
            } else {
                Length::Fill
            })
            .align_x(Horizontal::Left)
            .align_y(Vertical::Center)
            .boxed()
    };

    let name: Element<'_, Message> = match search_root.and_then(|root| relative_folder(entry, root))
    {
        Some(folder) => row![
            name,
            text(folder)
                .size(11.0)
                .color(look.secondary_text_color(entry, state))
                .wrapping(Wrapping::None)
                .width(Length::Fill)
        ]
        .spacing(8)
        .align_y(Vertical::Center)
        .boxed(),
        None => name,
    };

    if entry.is_dir() {
        row![
            expand_button,
            look.icon(
                text(FOLDER_ICON)
                    .font(ICON_FONT)
                    .color(look.icon_color(entry, state))
                    .width(18)
                    .align_y(Vertical::Center)
                    .boxed(),
                entry,
            ),
            name,
        ]
        .spacing(4)
        .padding(Padding::new(0.0).left(indent))
        .align_y(Vertical::Center)
        .boxed()
    } else {
        row![
            expand_button,
            look.icon(
                text(entry.kind().char_icon())
                    .font(ICON_FONT)
                    .color(look.icon_color(entry, state))
                    .width(16)
                    .align_y(Vertical::Center)
                    .boxed(),
                entry,
            ),
            name,
        ]
        .spacing(4)
        .padding(Padding::new(0.0).left(indent))
        .align_y(Vertical::Center)
        .boxed()
    }
}

fn render_date_cell<'a>(
    entry: &'a FileSystemEntry,
    state: &RowState,
    look: &Look<'a>,
) -> Element<'a, Message> {
    detail_cell(
        format_date(entry.modified()),
        Horizontal::Left,
        entry,
        state,
        look,
    )
}

fn render_size_cell<'a>(
    entry: &'a FileSystemEntry,
    state: &RowState,
    look: &Look<'a>,
) -> Element<'a, Message> {
    let size_text = if entry.is_dir() {
        "--".to_string()
    } else {
        format_size(entry.size())
    };
    detail_cell(size_text, Horizontal::Right, entry, state, look)
}

fn render_kind_cell<'a>(
    entry: &'a FileSystemEntry,
    state: &RowState,
    look: &Look<'a>,
) -> Element<'a, Message> {
    detail_cell(
        entry.kind().to_string(),
        Horizontal::Left,
        entry,
        state,
        look,
    )
}

/// Returns a date, size or kind cell.
fn detail_cell<'a>(
    value: String,
    align: Horizontal,
    entry: &FileSystemEntry,
    state: &RowState,
    look: &Look<'a>,
) -> Element<'a, Message> {
    // One line, ending in an ellipsis if too long
    text(value)
        .color(look.secondary_text_color(entry, state))
        .font(look.font)
        .size(ROW_TEXT_SIZE)
        .wrapping(Wrapping::None)
        .ellipsis(Ellipsis::End)
        .width(Length::Fill)
        .align_x(align)
        .align_y(Vertical::Center)
        .boxed()
}
