use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::metadata::PathMetadata;
use crate::hosts::host::is_local_ip;
use crate::message_handlers::host::refresh_host;
use crate::message_handlers::listing::refresh_directory;
use crate::message_handlers::network::refresh_network;
use crate::services::persistence::database::schema::Schema;
use crate::services::sort::order::SortOrder;
use crate::services::sort::state::{SortColumn, SortState};
use crate::ui::path::icon::size::IconSize;
use crate::ui::path::list::sort_column::EntriesSortColumn;
use crate::ui::path::path_type::PathType;
use crate::ui::sidebar::selection::SidebarSelection;
use iced::{Size, Task};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

const VIEW: &str = "view";
const LIST_COLUMN_WIDTHS: &str = "list_column_widths";
/// The list's width when its columns were last sized by hand ("" if never).
const LIST_COLUMNS_SIZED_FOR: &str = "list_columns_sized_for";
const NETWORK_COLUMN_WIDTHS: &str = "network_column_widths";
const COLUMN_VIEW_WIDTHS: &str = "column_view_widths";
const SIDEBAR_WIDTH: &str = "sidebar_width";
const PLACE: &str = "place";
const FAVORITE_INDEX: &str = "favorite_index";
const HOST: &str = "host";
const PATH: &str = "path";
const SORT_COLUMN: &str = "sort_column";
const SORT_ORDER: &str = "sort_order";
const WINDOW_SIZE: &str = "window_size";
const ICON_SIZE: &str = "icon_size";

/// Default window size, used first time or when the saved size is unusable.
pub const DEFAULT_WINDOW_SIZE: Size = Size::new(1440.0, 900.0);
/// Saved sizes are clamped to these, so the window always opens usable.
pub const MIN_WINDOW_SIZE: Size = Size::new(640.0, 400.0);
pub const MAX_WINDOW_SIZE: Size = Size::new(7680.0, 4320.0);
/// How long the window size must be unchanged before it is saved.
pub const WINDOW_SIZE_SETTLE: Duration = Duration::from_millis(500);

/// Where the window was: the sidebar selection and folder shown.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// Browsing a folder; `favorite` is the highlighted favorite and `host_ip` the host it's on.
    Folder {
        favorite: usize,
        host_ip: String,
        path: PathBuf,
    },
    Trash,
    Network,
    /// A host's drives (this computer, or a remote host by address).
    Host {
        ip: String,
    },
}

/// The layout saved between sessions.
#[derive(Clone, Debug, PartialEq)]
pub struct UiLayout {
    pub path_type: PathType,
    pub list_column_widths: Vec<f32>,
    pub list_columns_sized_for: Option<f32>,
    pub network_column_widths: Vec<f32>,
    pub column_view_widths: Vec<f32>,
    pub sidebar_width: f32,
    pub sort: SortState<EntriesSortColumn>,
    pub icon_size: IconSize,
    /// Rounded to whole pixels.
    pub window_size: (u32, u32),
    pub place: Place,
}

impl UiLayout {
    /// Returns the window's current layout.
    pub fn of(model: &Fyndyr) -> Self {
        let place = match &model.selected_sidebar {
            SidebarSelection::Favorite(index) => Place::Folder {
                favorite: *index,
                host_ip: model.host_ip.clone(),
                path: model.active_entry.path.clone(),
            },
            SidebarSelection::Trash => Place::Trash,
            SidebarSelection::Network => Place::Network,
            SidebarSelection::Host => Place::Host {
                ip: model.host_ip.clone(),
            },
            SidebarSelection::RemoteHost(id) => Place::Host {
                ip: model
                    .remote_hosts
                    .iter()
                    .find(|h| h.id == *id)
                    .map(|h| h.ip.clone())
                    .unwrap_or_else(|| model.host_ip.clone()),
            },
        };
        Self {
            path_type: model.path_type,
            list_column_widths: model.list_column_widths.widths().to_vec(),
            list_columns_sized_for: model.list_column_widths.sized_for(),
            network_column_widths: model.network_column_widths.widths().to_vec(),
            column_view_widths: model.column_view_widths.clone(),
            sidebar_width: model.sidebar_width.width(),
            sort: model.sort_entry_state,
            icon_size: model.icon_size,
            window_size: (
                model.window_size.width.round().max(0.0) as u32,
                model.window_size.height.round().max(0.0) as u32,
            ),
            place,
        }
    }

    fn to_values(&self) -> Vec<(&'static str, String)> {
        let mut values = vec![
            (VIEW, path_type_name(self.path_type).to_string()),
            (LIST_COLUMN_WIDTHS, join_widths(&self.list_column_widths)),
            (
                LIST_COLUMNS_SIZED_FOR,
                self.list_columns_sized_for
                    .map(|width| width.to_string())
                    .unwrap_or_default(),
            ),
            (
                NETWORK_COLUMN_WIDTHS,
                join_widths(&self.network_column_widths),
            ),
            (COLUMN_VIEW_WIDTHS, join_widths(&self.column_view_widths)),
            (SIDEBAR_WIDTH, self.sidebar_width.to_string()),
            (SORT_COLUMN, sort_column_name(self.sort.column).to_string()),
            (SORT_ORDER, sort_order_name(self.sort.order).to_string()),
            (ICON_SIZE, self.icon_size.pixels().to_string()),
            (
                WINDOW_SIZE,
                format!("{},{}", self.window_size.0, self.window_size.1),
            ),
        ];
        let (place, favorite, host, path) = match &self.place {
            Place::Folder {
                favorite,
                host_ip,
                path,
            } => (
                "folder",
                favorite.to_string(),
                host_ip.clone(),
                path.to_string_lossy().into_owned(),
            ),
            Place::Trash => ("trash", String::new(), String::new(), String::new()),
            Place::Network => ("network", String::new(), String::new(), String::new()),
            Place::Host { ip } => ("host", String::new(), ip.clone(), String::new()),
        };
        values.push((PLACE, place.to_string()));
        values.push((FAVORITE_INDEX, favorite));
        values.push((HOST, host));
        values.push((PATH, path));
        values
    }
}

fn path_type_name(path_type: PathType) -> &'static str {
    match path_type {
        PathType::List => "list",
        PathType::Icon => "icons",
        PathType::Column => "columns",
    }
}

fn path_type_from_name(name: &str) -> Option<PathType> {
    match name {
        "list" => Some(PathType::List),
        "icons" => Some(PathType::Icon),
        "columns" => Some(PathType::Column),
        _ => None,
    }
}

fn sort_column_name(column: EntriesSortColumn) -> &'static str {
    match column {
        EntriesSortColumn::Name => "name",
        EntriesSortColumn::DateModified => "date_modified",
        EntriesSortColumn::Size => "size",
        EntriesSortColumn::Kind => "kind",
    }
}

fn sort_column_from_name(name: &str) -> Option<EntriesSortColumn> {
    match name {
        "name" => Some(EntriesSortColumn::Name),
        "date_modified" => Some(EntriesSortColumn::DateModified),
        "size" => Some(EntriesSortColumn::Size),
        "kind" => Some(EntriesSortColumn::Kind),
        _ => None,
    }
}

fn sort_order_name(order: SortOrder) -> &'static str {
    match order {
        SortOrder::Ascending => "ascending",
        SortOrder::Descending => "descending",
    }
}

fn sort_order_from_name(name: &str) -> Option<SortOrder> {
    match name {
        "ascending" => Some(SortOrder::Ascending),
        "descending" => Some(SortOrder::Descending),
        _ => None,
    }
}

/// Returns the saved sort, if its column is known. A saved column without a usable direction starts in its first one.
fn sort_from_values(values: &HashMap<String, String>) -> Option<SortState<EntriesSortColumn>> {
    let column = values
        .get(SORT_COLUMN)
        .and_then(|c| sort_column_from_name(c))?;
    let order = values
        .get(SORT_ORDER)
        .and_then(|o| sort_order_from_name(o))
        .unwrap_or_else(|| column.first_order());
    Some(SortState { column, order })
}

/// Parses a saved size like "1440,900", clamped to the allowed opening sizes; `None` if it isn't two numbers.
pub fn window_size_from_text(text: &str) -> Option<Size> {
    let (width, height) = text.split_once(',')?;
    let width: f32 = width.trim().parse().ok().filter(|w: &f32| w.is_finite())?;
    let height: f32 = height.trim().parse().ok().filter(|h: &f32| h.is_finite())?;
    Some(Size::new(
        width.clamp(MIN_WINDOW_SIZE.width, MAX_WINDOW_SIZE.width),
        height.clamp(MIN_WINDOW_SIZE.height, MAX_WINDOW_SIZE.height),
    ))
}

/// Returns the size to open the window at: the one saved last session, else the default.
/// Read before the window is created, so it opens at that size.
pub fn saved_window_size(schema: &Schema) -> Size {
    schema
        .get_ui_state()
        .ok()
        .and_then(|values| {
            values
                .get(WINDOW_SIZE)
                .and_then(|v| window_size_from_text(v))
        })
        .unwrap_or(DEFAULT_WINDOW_SIZE)
}

/// Parses a saved icon size ("64"), snapped to the nearest step; `None` if it isn't a number.
pub fn icon_size_from_text(text: &str) -> Option<IconSize> {
    let pixels: f32 = text.trim().parse().ok().filter(|p: &f32| p.is_finite())?;
    Some(IconSize::nearest(pixels))
}

fn join_widths(widths: &[f32]) -> String {
    widths
        .iter()
        .map(|w| w.round().to_string())
        .collect::<Vec<_>>()
        .join(",")
}

/// Parses widths saved as "700,180,100"; a non-numeric part ends the list.
fn split_widths(text: &str) -> Vec<f32> {
    text.split(',')
        .map_while(|part| part.trim().parse::<f32>().ok().filter(|w| w.is_finite()))
        .collect()
}

fn place_from_values(values: &HashMap<String, String>) -> Option<Place> {
    let get = |key: &str| values.get(key).map(String::as_str).unwrap_or_default();
    match get(PLACE) {
        "folder" if !get(PATH).is_empty() => Some(Place::Folder {
            favorite: get(FAVORITE_INDEX).parse().unwrap_or(0),
            host_ip: get(HOST).to_string(),
            path: PathBuf::from(get(PATH)),
        }),
        "trash" => Some(Place::Trash),
        "network" => Some(Place::Network),
        "host" if !get(HOST).is_empty() => Some(Place::Host {
            ip: get(HOST).to_string(),
        }),
        _ => None,
    }
}

/// Saves the layout on exit, including an in-progress drag or unsettled window size
/// (`remember_layout` would wait, and no message follows Quit).
pub fn remember_layout_now(model: &mut Fyndyr) {
    model.column_resize_state = None;
    model.list_column_widths.end_resize();
    model.network_column_widths.end_resize();
    model.sidebar_width.end_resize();
    model.window_resized_at = None;
    remember_layout(model);
}

/// Saves the layout if it changed since last saved. Called after every message;
/// writes wait until a drag ends or a resize has settled.
pub fn remember_layout(model: &mut Fyndyr) {
    if model.column_resize_state.is_some()
        || model.list_column_widths.is_resizing()
        || model.network_column_widths.is_resizing()
        || model.sidebar_width.is_resizing()
        || model
            .window_resized_at
            .is_some_and(|at| at.elapsed() < WINDOW_SIZE_SETTLE)
    {
        return;
    }
    let layout = UiLayout::of(model);
    if model.saved_layout.as_ref() == Some(&layout) {
        return;
    }
    // Remembered even on failure, so an unwritable database isn't retried on every message
    if let Err(e) = model.schema.save_ui_state(&layout.to_values()) {
        tracing::error!("Couldn't save the window layout to fyndyr.db: {e}");
    }
    model.saved_layout = Some(layout);
}

fn local_entry(path: PathBuf) -> FileSystemEntry {
    let metadata = path
        .metadata()
        .ok()
        .map(|metadata| PathMetadata::from_local(metadata, &path));
    FileSystemEntry::new(path, metadata)
}

/// Restores last session's layout: view and widths, then the folder and sidebar item.
/// A folder given on the command line wins over the saved one; a missing folder opens its favorite's folder, or Home.
/// Remote hosts aren't connected at startup; the window opens at Home and the host logs in when clicked.
pub fn restore_layout(
    home_dir: &Path,
    folder_from_args: Option<PathBuf>,
    model: &mut Fyndyr,
) -> Task<Message> {
    let values = model.schema.get_ui_state().unwrap_or_else(|e| {
        tracing::error!("Couldn't read the window layout from fyndyr.db: {e}");
        HashMap::new()
    });

    if let Some(path_type) = values.get(VIEW).and_then(|v| path_type_from_name(v)) {
        model.path_type = path_type;
    }
    if let Some(widths) = values.get(LIST_COLUMN_WIDTHS) {
        model.list_column_widths.set_widths(&split_widths(widths));
    }
    model.list_column_widths.set_sized_for(
        values
            .get(LIST_COLUMNS_SIZED_FOR)
            .and_then(|width| width.parse().ok()),
    );
    if let Some(widths) = values.get(NETWORK_COLUMN_WIDTHS) {
        model
            .network_column_widths
            .set_widths(&split_widths(widths));
    }
    if let Some(widths) = values.get(COLUMN_VIEW_WIDTHS) {
        model.column_view_widths = split_widths(widths);
    }
    if let Some(width) = values.get(SIDEBAR_WIDTH).and_then(|w| w.parse().ok()) {
        model.sidebar_width.set_width(width);
    }
    if let Some(sort) = sort_from_values(&values) {
        model.sort_entry_state = sort;
    }
    if let Some(size) = values.get(ICON_SIZE).and_then(|v| icon_size_from_text(v)) {
        model.icon_size = size;
    }
    // Lays out for the opening size until the window reports its own
    if let Some(size) = values
        .get(WINDOW_SIZE)
        .and_then(|v| window_size_from_text(v))
    {
        model.window_size = size;
    }

    let task = match folder_from_args {
        Some(folder) => open_folder(0, folder, model),
        None => restore_place(home_dir, place_from_values(&values), model),
    };
    model.saved_layout = Some(UiLayout::of(model));
    task
}

fn restore_place(home_dir: &Path, place: Option<Place>, model: &mut Fyndyr) -> Task<Message> {
    let favorite_folder = |model: &Fyndyr, index: usize| {
        model
            .favorites
            .get(index)
            .map(|f| f.entry.path.clone())
            .filter(|path| path.is_dir())
    };
    match place {
        Some(Place::Folder {
            favorite,
            host_ip,
            path,
        }) if is_local_ip(&host_ip) => {
            let favorite = if favorite < model.favorites.len() {
                favorite
            } else {
                0
            };
            if path.is_dir() {
                open_folder(favorite, path, model)
            } else if let Some(folder) = favorite_folder(model, favorite) {
                tracing::info!("{} is gone, opening its favorite", path.display());
                open_folder(favorite, folder, model)
            } else {
                tracing::info!("{} is gone, opening Home", path.display());
                open_folder(0, home_dir.to_path_buf(), model)
            }
        }
        Some(Place::Trash) => {
            model.selected_sidebar = SidebarSelection::Trash;
            model.active_entry = model.trash_item.entry.clone();
            refresh_directory(model)
        }
        Some(Place::Network) => refresh_network(model),
        Some(Place::Host { ip }) if is_local_ip(&ip) => refresh_host(model.local_host(), model),
        // Opens Home when on a remote host or nothing was saved
        _ => open_folder(0, home_dir.to_path_buf(), model),
    }
}

fn open_folder(favorite: usize, path: PathBuf, model: &mut Fyndyr) -> Task<Message> {
    model.selected_sidebar = SidebarSelection::Favorite(favorite);
    model.host_ip = "127.0.0.1".to_string();
    model.active_entry = local_entry(path);
    refresh_directory(model)
}
