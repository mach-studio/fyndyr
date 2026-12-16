use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::message_handlers::drop::dragged_items;
use crate::ui::colors::FyndyrColor;
use crate::ui::context_menu::target::ContextMenuTarget;
use crate::ui::fonts::{semibold_text_font, text_font, ICON_FONT};
use crate::ui::hover::event::HoverEvent;
use crate::ui::hover::target::HoverTarget;
use crate::ui::icons::{FOLDER_ICON, GRIPPER_GRIP, RIGHT_ARROW_ICON};
use crate::ui::search::results::relative_folder;
use crate::ui::shared::info_sections::info_preview_section;
use crate::ui::shared::link_badge::with_link_badge;
use crate::ui::shared::rename_field::rename_field;
use crate::ui::styles::{
    column_view_scrollbar, inactive_column_path_style, list_background_style, rule_style,
    selected_column_path_style,
};
use crate::ui::surfaces::{selection_colors, Surfaces};
use crate::ui::table::rows::{row_key, virtual_rows, ScrollWindow};
use crate::utils::{format_date_long, format_known_date_long, format_size, with_commas};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::mouse_area;
use iced::widget::{column, container, row, rule, scrollable, text, tooltip};
use iced::{Color, Element, Length, Padding, Widget};
use std::ops::Range;
use std::path::Path;

const SCROLLBAR_WIDTH: f32 = 8.0;
/// Size of an item's name in a column, and of the rename field that replaces it.
pub const COLUMN_NAME_TEXT_SIZE: f32 = 14.0;

/// Returns the column view.
pub fn column_content(model: &Fyndyr) -> Element<'_, Message> {
    column![
        main_heading(model),
        container(main_content(model)).style(list_background_style)
    ]
    .width(Length::Fill)
    .spacing(0.0)
    .boxed()
}

/// Width of the single column search results are shown in.
pub const SEARCH_COLUMN_WIDTH: f32 = 480.0;
pub const COLUMN_ROW_HEIGHT: f32 = 28.0;
pub const COLUMN_ROW_SPACING: f32 = 4.0;
pub const COLUMN_GRIP_WIDTH: f32 = 10.0;
pub const COLUMN_SEPARATOR: f32 = 0.1;
pub const PREVIEW_COLUMN_WIDTH: f32 = 500.0;

/// Returns search results in a single "Search Results" column, since they don't form one tree,
/// each name followed by its folder relative to the search root. Opening a folder leaves the search.
pub fn column_search_results(model: &Fyndyr) -> Element<'_, Message> {
    let surfaces = Surfaces::of(&model.settings.theme());
    let root = model.search.root.as_path();

    let shown = visible_entries(&model.search.results, model);
    let rows = column_rows(
        &model.search.column_scroll,
        shown.len(),
        model.window_size.height,
    );
    let entries = virtual_rows(
        shown.len(),
        rows,
        COLUMN_ROW_HEIGHT,
        COLUMN_ROW_SPACING,
        |index| {
            let entry = shown[index];
            (row_key(&entry.path), search_result_cell(entry, root, model))
        },
    );
    let results = column_scroller(
        entries.boxed(),
        model.search.column_results_id.clone(),
        model.search.column_scroll,
        shown.len(),
        SEARCH_COLUMN_WIDTH,
        None,
        model,
    );
    let results = column![
        text("Search Results")
            .size(12)
            .color(surfaces.secondary_text)
            .width(Length::Fill),
        results,
    ]
    .spacing(4)
    .padding(Padding::new(0.0).top(4.0))
    .width(SEARCH_COLUMN_WIDTH)
    .height(Length::Fill);

    let mut columns = row![results, rule::vertical(COLUMN_SEPARATOR).style(rule_style)]
        .width(Length::Shrink)
        .height(Length::Fill);
    if let Some(entry) = shown_search_preview(model) {
        columns = columns.push(
            column![container(preview_column(entry, model))
                .width(PREVIEW_COLUMN_WIDTH)
                .height(Length::Shrink)]
            .width(PREVIEW_COLUMN_WIDTH)
            .boxed(),
        );
    }

    column![
        main_heading(model),
        container(horizontal_strip(columns.boxed(), model)).style(list_background_style)
    ]
    .width(Length::Fill)
    .spacing(0.0)
    .boxed()
}

/// Returns the search result previewed next to the Search Results column, if still in the results and selected.
fn shown_search_preview(model: &Fyndyr) -> Option<&FileSystemEntry> {
    let entry = model.search.preview.as_ref()?;
    let shown = model.selected_entries.len() == 1
        && model.selected_entries.contains(entry)
        && model.search.results.contains(entry);
    shown.then_some(entry)
}

/// Returns one search result, selected and dragged as in the list, so the selection carries over between views.
fn search_result_cell<'a>(
    entry: &'a FileSystemEntry,
    root: &Path,
    model: &'a Fyndyr,
) -> Element<'a, Message> {
    let is_renaming = is_renaming(entry, model);

    let is_selected = model.selected_entries.contains(entry) || is_renaming;
    let icon = if entry.is_dir() {
        FOLDER_ICON
    } else {
        entry.kind().char_icon()
    };
    let color = get_entry_color(entry, is_selected, model);

    let mut line = row![
        entry_icon(
            text(icon)
                .font(ICON_FONT)
                .color(get_icon_color(entry, is_selected, model))
                .width(18)
                .align_x(Horizontal::Left)
                .align_y(Vertical::Center)
                .boxed(),
            entry,
            model,
        ),
        name_label(
            entry,
            color,
            Length::Shrink,
            Some(text::Wrapping::None),
            model
        ),
    ]
    .spacing(4)
    .padding(Padding::new(0.0).left(15.0).right(5.0))
    .align_y(Vertical::Center);
    // While renaming, the field takes the row; the folder returns afterwards
    if let Some(folder) = relative_folder(entry, root).filter(|_| !is_renaming) {
        let folder_color = if is_selected {
            color
        } else {
            Surfaces::of(&model.settings.theme()).secondary_text
        };
        line = line.push(
            text(folder)
                .size(11)
                .color(folder_color)
                .wrapping(text::Wrapping::None)
                .width(Length::Fill)
                .boxed(),
        );
    }

    mouse_area(
        container(line)
            .height(COLUMN_ROW_HEIGHT)
            .align_y(Vertical::Center)
            .width(Length::Fill)
            .clip(true)
            .style({
                let focused = model.window_focused;
                move |theme: &iced::Theme| {
                    if is_selected {
                        selected_column_path_style(theme, focused)
                    } else {
                        inactive_column_path_style(theme)
                    }
                }
            }),
    )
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

fn main_heading(_model: &Fyndyr) -> Element<'_, Message> {
    row![
        column![row![rule::horizontal(0.25).style(rule_style),].padding(Padding::new(0.0)),]
            .padding(Padding::new(0.0))
    ]
    .height(5)
    .padding(Padding::new(0.0))
    .boxed()
}

fn main_content(model: &Fyndyr) -> Element<'_, Message> {
    let mut row = row![]
        .width(Length::Shrink)
        .height(Length::Fill)
        .spacing(0.0)
        .padding(Padding::new(0.0));

    for (column_index, directory_column) in model.directory_columns.iter().enumerate() {
        let shown = visible_entries(&directory_column.entries, model);
        let rows = column_rows(
            &directory_column.scroll,
            shown.len(),
            model.window_size.height,
        );
        let entries = virtual_rows(
            shown.len(),
            rows,
            COLUMN_ROW_HEIGHT,
            COLUMN_ROW_SPACING,
            |index| {
                let entry = shown[index];
                (
                    row_key(&entry.path),
                    render_name_cell(entry, column_index, model),
                )
            },
        );
        row = row.push(column_scroller(
            entries.boxed(),
            directory_column.scroll_id.clone(),
            directory_column.scroll,
            shown.len(),
            directory_column.width,
            Some(&directory_column.path),
            model,
        ));

        row = row.push(rule::vertical(COLUMN_SEPARATOR).style(rule_style).boxed());

        row = row.push(
            mouse_area(
                container(
                    text(GRIPPER_GRIP)
                        .font(ICON_FONT)
                        .size(10)
                        .color(FyndyrColor::TRANSPARENT),
                )
                .height(Length::Fill)
                .width(COLUMN_GRIP_WIDTH),
            )
            .on_press(Message::StartColumnResize {
                index: column_index,
            })
            .interaction(iced::mouse::Interaction::ResizingColumn)
            .boxed(),
        );
    }

    if let Some(entry) = &model.preview_column {
        row = row.push(
            column![container(preview_column(entry, model))
                .width(PREVIEW_COLUMN_WIDTH)
                .height(Length::Shrink)]
            .width(PREVIEW_COLUMN_WIDTH)
            .boxed(),
        );
    }

    horizontal_strip(row.boxed(), model)
}

fn render_name_cell<'a>(
    entry: &'a FileSystemEntry,
    column_index: usize,
    model: &'a Fyndyr,
) -> Element<'a, Message> {
    let is_renaming = is_renaming(entry, model);
    // Highlights the renamed item like a selected one
    let is_selected = is_renaming
        || model
            .directory_columns
            .get(column_index)
            .and_then(|column| column.selected.as_ref())
            == Some(&entry.path);
    let color = get_entry_color(entry, is_selected, model);

    let (icon, icon_color) = if entry.is_dir() {
        (FOLDER_ICON, get_icon_color(entry, is_selected, model))
    } else {
        (entry.kind().char_icon(), color)
    };
    let mut line = row![
        entry_icon(
            text(icon)
                .font(ICON_FONT)
                .color(icon_color)
                .width(18)
                .align_x(Horizontal::Left)
                .align_y(Vertical::Center)
                .boxed(),
            entry,
            model,
        ),
        name_label(
            entry,
            color,
            Length::Fill,
            Some(text::Wrapping::None),
            model
        ),
    ];
    if entry.is_dir() {
        line = line.push(
            text(RIGHT_ARROW_ICON)
                .font(ICON_FONT)
                .color(color)
                .size(12)
                .align_x(Horizontal::Right)
                .align_y(Vertical::Center)
                .boxed(),
        );
    }

    mouse_area(
        container(
            line.padding(Padding::new(0.0).left(15.0).right(5.0))
                .align_y(Vertical::Center),
        )
        .height(COLUMN_ROW_HEIGHT)
        .width(Length::Fill)
        .align_y(Vertical::Center)
        .clip(true)
        .style({
            let focused = model.window_focused;
            move |theme: &iced::Theme| {
                if is_selected {
                    selected_column_path_style(theme, focused)
                } else {
                    inactive_column_path_style(theme)
                }
            }
        }),
    )
    .on_press(Message::ColumnEntryPressed {
        index: column_index,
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

/// Returns whether this item is being renamed.
fn is_renaming(entry: &FileSystemEntry, model: &Fyndyr) -> bool {
    matches!(
        &model.rename_state,
        Some(rename) if rename.target.is_path(&entry.path)
    )
}

/// Returns an item's name, or the rename field in its place. A press in the field is taken by the field, so the row doesn't navigate.
fn name_label<'a>(
    entry: &'a FileSystemEntry,
    color: Color,
    width: Length,
    wrapping: Option<text::Wrapping>,
    model: &'a Fyndyr,
) -> Element<'a, Message> {
    match &model.rename_state {
        Some(rename) if rename.target.is_path(&entry.path) => {
            rename_field(&rename.text, COLUMN_NAME_TEXT_SIZE, text_font(model)).boxed()
        }
        _ => {
            let name = text(entry.name())
                .size(COLUMN_NAME_TEXT_SIZE)
                .color(color)
                .width(width);
            let name = match wrapping {
                Some(wrapping) => name.wrapping(wrapping).boxed(),
                None => name.boxed(),
            };
            tooltip(name, text(entry.path.display().to_string()).size(12))
                .position(tooltip::Position::Bottom)
                .boxed()
        }
    }
}

fn preview_column<'a>(entry: &'a FileSystemEntry, model: &'a Fyndyr) -> Element<'a, Message> {
    let mut content = column![].width(500).spacing(5).align_x(Horizontal::Center);

    content = content.push(info_preview_section(entry, model));

    let text_size = 12;

    content = content
        .push(
            row![
                text(entry.name())
                    .font(semibold_text_font(model))
                    .size(16)
                    .width(Length::Shrink)
                    .align_x(Horizontal::Left),
                text(format_size(entry.metadata.as_ref().map_or(0, |m| m.size)))
                    .font(semibold_text_font(model))
                    .size(14)
                    .width(Length::Fill)
                    .align_x(Horizontal::Right),
            ]
            .width(360)
            .padding(Padding::new(0.0).top(4.0).bottom(16.0))
            .boxed(),
        )
        .push(
            row![column![
                row![
                    text("Kind:").size(text_size),
                    text(entry.kind().to_string())
                        .size(text_size)
                        .width(Length::Fill)
                        .align_x(Horizontal::Right),
                ],
                row![
                    text("Size:").size(text_size),
                    text(format!(
                        "{} bytes  ({} on disk)",
                        with_commas(entry.metadata.as_ref().map_or(0, |m| m.size)),
                        format_size(entry.metadata.as_ref().map_or(0, |m| m.size))
                    ))
                    .size(text_size)
                    .width(Length::Fill)
                    .align_x(Horizontal::Right),
                ],
                row![
                    text("Created:").size(text_size),
                    text(format_known_date_long(
                        entry.metadata.as_ref().and_then(|m| m.created)
                    ))
                    .size(text_size)
                    .width(Length::Fill)
                    .align_x(Horizontal::Right),
                ],
                row![
                    text("Modified:").size(text_size),
                    text(format_date_long(
                        entry.metadata.as_ref().map_or(0, |m| m.modified)
                    ))
                    .size(text_size)
                    .width(Length::Fill)
                    .align_x(Horizontal::Right),
                ],
            ]
            .spacing(5)]
            .width(320)
            .boxed(),
        );

    container(content)
        .width(Length::Shrink)
        .height(Length::Shrink)
        .padding(Padding::new(10.0))
        .boxed()
}

/// Returns an item's icon, marked if it is a symbolic link.
fn entry_icon<'a>(
    icon: Element<'a, Message>,
    entry: &FileSystemEntry,
    model: &Fyndyr,
) -> Element<'a, Message> {
    let surfaces = Surfaces::of(&model.settings.theme());
    with_link_badge(icon, entry, 8.0, surfaces.text, surfaces.list)
}

fn get_entry_color(entry: &FileSystemEntry, is_selected: bool, model: &Fyndyr) -> Color {
    let surfaces = Surfaces::of(&model.settings.theme());
    if is_selected {
        selection_colors(&model.settings.theme(), model.window_focused).1
    } else if model.selected_entries.contains(entry)
        || model.entry_hover_path == Some(entry.path.clone())
    {
        surfaces.emphasis
    } else if entry.is_readonly() || entry.is_broken_link() {
        model.settings.theme().palette().background.weakest.text
    } else if entry.is_hidden() {
        model.settings.theme().palette().background.weak.text
    } else {
        model.settings.theme().palette().background.base.text
    }
}

fn get_icon_color(entry: &FileSystemEntry, is_selected: bool, model: &Fyndyr) -> Color {
    let color = if entry.is_dir() {
        FyndyrColor::FOLDER_BLUE
    } else {
        get_entry_color(entry, is_selected, model)
    };
    if entry.is_readonly() || entry.is_broken_link() {
        color.scale_alpha(4.4)
    } else if entry.is_hidden() {
        color.scale_alpha(7.7)
    } else {
        color
    }
}

/// Filtering applies to the complete collection before its render window.
pub fn visible_entries<'a>(
    entries: &'a [FileSystemEntry],
    model: &Fyndyr,
) -> Vec<&'a FileSystemEntry> {
    entries
        .iter()
        .filter(|entry| model.settings.show_hidden_files || !entry.is_hidden())
        .filter(|entry| model.settings.show_readonly_files || !entry.is_readonly())
        .collect()
}

pub fn column_rows(window: &ScrollWindow, count: usize, fallback_height: f32) -> Range<usize> {
    window.rows(
        count,
        COLUMN_ROW_HEIGHT + COLUMN_ROW_SPACING,
        fallback_height,
    )
}

pub fn column_reveal_offset(
    window: &ScrollWindow,
    index: usize,
    count: usize,
    fallback_height: f32,
) -> (f32, f32) {
    if count == 0 {
        return (0.0, 0.0);
    }
    let height = if window.viewport_height > 0.0 {
        window.viewport_height
    } else {
        fallback_height
    };
    let pitch = COLUMN_ROW_HEIGHT + COLUMN_ROW_SPACING;
    let total = count as f32 * pitch - COLUMN_ROW_SPACING;
    let maximum = (total - height).max(0.0);
    let current = window.scroll_y.clamp(0.0, maximum);
    let top = index.min(count - 1) as f32 * pitch;
    let bottom = top + COLUMN_ROW_HEIGHT;
    let offset = if top < current {
        top
    } else if bottom > current + height {
        bottom - height
    } else {
        current
    };
    (offset.clamp(0.0, maximum), maximum)
}

fn column_scroller<'a>(
    body: Element<'a, Message>,
    id: iced::widget::Id,
    reported: ScrollWindow,
    count: usize,
    width: f32,
    folder: Option<&Path>,
    model: &'a Fyndyr,
) -> Element<'a, Message> {
    let height = model.window_size.height;
    let report_id = id.clone();
    let scroller = scrollable(body)
        .id(id.clone())
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(SCROLLBAR_WIDTH)
                .scroller_width(SCROLLBAR_WIDTH),
        ))
        .width(width)
        .height(Length::Fill)
        .auto_scroll(true)
        .spacing(0.0)
        .style(column_view_scrollbar)
        .on_scroll(move |scroll| {
            let window = ScrollWindow::of(&scroll.viewport);
            let moved = (window.scroll_y - reported.scroll_y).abs() >= 1.0;
            (moved
                || reported.needs_report(
                    &window,
                    count,
                    COLUMN_ROW_HEIGHT + COLUMN_ROW_SPACING,
                    height,
                ))
            .then(|| Message::ColumnScrolled {
                id: report_id.clone(),
                window,
            })
        });
    let release_id = id.clone();
    let exit_id = id.clone();
    let mut area = mouse_area(scroller)
        .on_release(Message::ColumnReleased { id: release_id })
        .on_exit(Message::ColumnDragMoved {
            id: exit_id,
            y: None,
        });
    // Right-clicking empty space opens this column's folder menu; search results have none
    if let Some(folder) = folder {
        area = area.on_right_press(Message::OpenContextMenu {
            target: ContextMenuTarget::Background(FileSystemEntry::new(folder.to_path_buf(), None)),
        });
    }
    if dragged_items(model).is_some() {
        area.on_move(move |point| Message::ColumnDragMoved {
            id: id.clone(),
            y: Some(point.y),
        })
        .boxed()
    } else {
        area.boxed()
    }
}

fn horizontal_strip<'a>(body: Element<'a, Message>, model: &'a Fyndyr) -> Element<'a, Message> {
    let strip = &model.column_strip;
    let (id, offset, width) = (strip.id.clone(), strip.offset, strip.viewport_width);
    scrollable(body)
        .id(id.clone())
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new()
                .width(SCROLLBAR_WIDTH)
                .scroller_width(SCROLLBAR_WIDTH),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(column_view_scrollbar)
        .on_scroll(move |scroll| {
            let next_offset = scroll.viewport.absolute_offset().x;
            let next_width = scroll.viewport.bounds.width;
            ((next_offset - offset).abs() >= 1.0 || next_width != width).then(|| {
                Message::ColumnStripScrolled {
                    id: id.clone(),
                    offset: next_offset,
                    width: next_width,
                }
            })
        })
        .boxed()
}
