use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::services::sort::order::SortOrder;
use crate::services::sort::state::SortState;
use crate::ui::colors::FyndyrColor;
use crate::ui::fonts::{semibold_text_font, text_font, ICON_FONT};
use crate::ui::icons::{SORT_ASC_ICON, SORT_DESC_ICON};
use crate::ui::styles::{
    column_divider_style, default_button_style, heading_separator_style, vertical_rule_spacer_style,
};
use crate::ui::surfaces::Surfaces;
use crate::ui::table::column::TableColumn;
use crate::ui::table::column_widths::ColumnWidths;
use iced::alignment::{Horizontal, Vertical};
use iced::border::Radius;
use iced::widget::button::Button;
use iced::widget::{button, container, mouse_area, row, rule, text, Row};
use iced::{Background, Border, Color, Element, Length, Padding, Theme, Widget};

const COLUMN_SPACING: f32 = 10.0;

const TABLE_SIDE_PADDING: f32 = 4.0;

// Rows are rounded and inset, like Finder's
pub const ROW_INSET: f32 = 10.0;
pub const ROW_RADIUS: f32 = 6.0;

const DIVIDER_GRAB_PADDING: f32 = 4.0;

const SCROLLER_ALLOWANCE: f32 = 12.0;

/// Returns the width a table with `columns` columns uses besides the columns (see `ColumnWidths::fitted`).
pub fn table_overhead(columns: usize) -> f32 {
    let dividers = columns.saturating_sub(1) as f32;
    2.0 * (ROW_INSET + TABLE_SIDE_PADDING)
        + dividers * (2.0 * COLUMN_SPACING + 1.0 + 2.0 * DIVIDER_GRAB_PADDING)
        + SCROLLER_ALLOWANCE
}

/// Returns a table's heading row: a sort button per column with draggable dividers.
/// `leading_inset` aligns the first title with its cell text.
pub fn table_heading<'a, C: TableColumn>(
    widths: &ColumnWidths<C>,
    sort: &SortState<C>,
    leading_inset: f32,
    on_sort: impl Fn(C) -> Message,
    on_resize: impl Fn(C) -> Message,
    model: &'a Fyndyr,
) -> Element<'a, Message> {
    let mut heading = row![]
        .spacing(COLUMN_SPACING)
        .padding(Padding::new(0.0).horizontal(ROW_INSET + TABLE_SIDE_PADDING))
        .align_y(Vertical::Bottom)
        .height(30);

    for (index, &column) in C::ALL.iter().enumerate() {
        let inset = if index == 0 { leading_inset } else { 0.0 };
        let is_last = index + 1 == C::ALL.len();
        // Last column fills the remaining space
        let width = if is_last {
            Length::Fill
        } else {
            Length::Fixed(widths.width(column))
        };

        heading = heading.push(
            heading_button(column, sort, model)
                .width(width)
                .padding(Padding::new(0.0).left(inset).bottom(5.0))
                .on_press(on_sort(column))
                .boxed(),
        );

        if !is_last {
            heading = heading.push(header_divider(on_resize(column)));
        }
    }

    heading.boxed()
}

/// Returns a data row with one cell per column, in `TableColumn::ALL` order.
pub fn table_row<'a, C: TableColumn>(
    widths: &ColumnWidths<C>,
    cells: impl IntoIterator<Item = Element<'a, Message>>,
) -> Row<Element<'a, Message>> {
    let mut data_row = row![]
        .spacing(COLUMN_SPACING)
        .width(Length::Fill)
        .padding(Padding::new(0.0).horizontal(TABLE_SIDE_PADDING))
        .align_y(Vertical::Center);

    for (index, (&column, cell)) in C::ALL.iter().zip(cells).enumerate() {
        if index > 0 {
            data_row = data_row.push(cell_divider());
        }
        let is_last = index + 1 == C::ALL.len();
        // Last column fills the remaining space
        let width = if is_last {
            Length::Fill
        } else {
            Length::Fixed(widths.width(column))
        };
        data_row = data_row.push(container(cell).width(width).clip(true).boxed());
    }

    data_row
}

/// Returns the background of an unselected data row; every other row is striped.
pub fn stripe(index: usize, surfaces: &Surfaces) -> Option<Color> {
    (index % 2 == 1).then_some(surfaces.stripe)
}

/// Returns a data row on the list background, rounded and inset.
pub fn table_row_frame<'a>(
    data_row: Element<'a, Message>,
    background: Option<Color>,
    text_color: Option<Color>,
) -> Element<'a, Message> {
    container(
        container(data_row)
            .width(Length::Fill)
            .style(move |_: &Theme| container::Style {
                text_color,
                background: background.map(Background::Color),
                border: Border {
                    radius: Radius::new(ROW_RADIUS),
                    ..Default::default()
                },
                ..Default::default()
            }),
    )
    .width(Length::Fill)
    .padding(Padding::new(0.0).horizontal(ROW_INSET))
    .boxed()
}

/// Returns the line under a table heading.
pub fn heading_separator<'a>() -> Element<'a, Message> {
    rule::horizontal(1).style(heading_separator_style).boxed()
}

/// Returns a column heading's sort button; the arrow shows on the active sort column.
fn heading_button<'a, C: TableColumn>(
    column: C,
    sort: &SortState<C>,
    model: &'a Fyndyr,
) -> Button<'a, Message, Row<Element<'a, Message>>> {
    let arrow = match sort.order {
        SortOrder::Ascending => SORT_ASC_ICON,
        SortOrder::Descending => SORT_DESC_ICON,
    };

    let surfaces = Surfaces::of(&model.settings.theme());
    let is_sorted = sort.column == column;

    let arrow = text(arrow)
        .font(ICON_FONT)
        .color(if is_sorted {
            surfaces.secondary_text
        } else {
            FyndyrColor::TRANSPARENT
        })
        .size(10)
        .boxed();

    let align = column.align();

    let title = text(column.to_string())
        .size(13)
        .font(if is_sorted {
            semibold_text_font(model)
        } else {
            text_font(model)
        })
        .color(if is_sorted {
            surfaces.text
        } else {
            surfaces.secondary_text
        })
        .width(Length::Fill)
        .align_x(align)
        .boxed();

    // The arrow sits opposite the title's alignment
    let content = if align == Horizontal::Right {
        row![arrow, title]
    } else {
        row![title, arrow]
    };

    button(content.spacing(10).align_y(Vertical::Center)).style(default_button_style)
}

/// Returns the draggable divider to the right of a heading column.
fn header_divider<'a>(on_press: Message) -> Element<'a, Message> {
    mouse_area(
        container(rule::vertical(1).style(column_divider_style))
            .height(Length::Fill)
            .padding(Padding::new(0.0).horizontal(DIVIDER_GRAB_PADDING)),
    )
    .on_press(on_press)
    .interaction(iced::mouse::Interaction::ResizingColumn)
    .boxed()
}

/// Returns an invisible divider in the data rows, as wide as the header divider.
fn cell_divider<'a>() -> Element<'a, Message> {
    container(rule::vertical(1).style(vertical_rule_spacer_style))
        .height(Length::Fill)
        .padding(Padding::new(0.0).horizontal(DIVIDER_GRAB_PADDING))
        .boxed()
}
