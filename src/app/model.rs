use crate::app::settings::Settings;
use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::local::FileSystemLocal;
use crate::file_systems::operations::FileSystem;
use crate::file_systems::tagged_entries::TaggedEntries;
use crate::hosts::connection::HostConnection;
use crate::hosts::disk_actions::DiskAction;
use crate::hosts::drive::Drive;
use crate::hosts::erase_identity::DeviceRoots;
use crate::hosts::host::Host;
use crate::hosts::login_dialog_state::LoginDialogState;
use crate::hosts::network_device::NetworkDevice;
use crate::services::drag_and_drop::state::DragState;
use crate::services::forward_history::ForwardHistory;
use crate::services::generation::Generation;
use crate::services::persistence::database::schema::Schema;
use crate::services::persistence::layout::{UiLayout, DEFAULT_WINDOW_SIZE};
use crate::services::rename_state::RenameState;
use crate::services::sort::state::SortState;
use crate::ui::confirm_dialog::state::ConfirmDialog;
use crate::ui::context_menu::state::ContextMenuState;
use crate::ui::favorite::sidebar_item::FavoriteSidebarItem;
use crate::ui::host::erase_sheet::EraseSheet;
use crate::ui::host::first_aid_sheet::FirstAidSheet;
use crate::ui::host::sidebar_item::HostSidebarItem;
use crate::ui::info::overlay::InfoOverlay;
use crate::ui::info::sections::InfoSections;
use crate::ui::jobs::state::Jobs;
use crate::ui::network::sort_column::DevicesSortColumn;
use crate::ui::path::column::directory_column::{ColumnStrip, DirectoryColumn};
use crate::ui::path::column::resize_state::ColumnResizeState;
use crate::ui::path::icon::size::IconSize;
use crate::ui::path::icon::thumbnail::Thumbnail;
use crate::ui::path::list::sort_column::EntriesSortColumn;
use crate::ui::path::path_type::PathType;
use crate::ui::search::state::SearchState;
use crate::ui::sidebar::selection::SidebarSelection;
use crate::ui::sidebar::width::SidebarWidth;
use crate::ui::table::column_widths::ColumnWidths;
use crate::ui::table::rows::ScrollWindow;
use crate::ui::toast::state::Toasts;
use crate::ui::trash::sidebar_item::TrashSidebarItem;
use iced::keyboard::Modifiers;
use iced::widget::Id;
use iced::{Point, Size};
use std::collections::{HashMap, HashSet};
use std::fmt::{Debug, Formatter, Result};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// A name to edit once its folder has been listed.
/// `column` tells which load (`column_load` or `folder_load`) the listing uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingRename {
    pub path: PathBuf,
    pub generation: u64,
    pub column: bool,
}

pub struct Fyndyr {
    pub favorites: Vec<FavoriteSidebarItem>,
    pub local_host_item: HostSidebarItem,
    pub trash_item: TrashSidebarItem,
    pub selected_sidebar: SidebarSelection,
    pub remote_hosts: Vec<HostSidebarItem>,
    pub favorite_hover_index: Option<usize>,

    pub file_system: Arc<dyn FileSystem>,
    pub file_system_entries: Vec<FileSystemEntry>,
    pub folder_emptiness: HashMap<(crate::file_systems::operations::FileSystemId, PathBuf), bool>,
    pub folder_icon_checks: crate::message_handlers::folder_icons::FolderIconChecks,
    /// The icon view's icons, drawn ahead in the background.
    pub icon_rasters: crate::ui::path::icon::raster::IconRasters,

    pub forward_history: ForwardHistory,
    pub active_entry: FileSystemEntry,
    pub anchor_entry: Option<FileSystemEntry>,
    pub selected_entries: HashSet<FileSystemEntry>,
    pub directory_columns: Vec<DirectoryColumn>,
    pub column_strip: ColumnStrip,
    // Column whose first item is selected once listed (keyboard Right in column view, like Finder)
    pub select_first_column: Option<std::path::PathBuf>,

    // Column view widths the user dragged, by position (0 is the leftmost)
    pub column_view_widths: Vec<f32>,
    pub preview_column: Option<FileSystemEntry>,
    pub list_column_widths: ColumnWidths<EntriesSortColumn>,
    pub sidebar_width: SidebarWidth,
    pub column_resize_state: Option<ColumnResizeState>,
    pub expanded_entries: HashSet<PathBuf>,
    pub image_cache: HashMap<PathBuf, Thumbnail>,
    pub image_previews_requested: HashSet<PathBuf>,
    pub image_previews_failed: HashSet<PathBuf>,
    pub text_cache: HashMap<PathBuf, String>,
    /// What a text file's icon shows of its start in `text_cache`; only files that have text.
    pub page_texts: HashMap<PathBuf, String>,
    /// Files whose start was read and is plain text; icon view shows them on a page (see `ui::path::icon::text_page`).
    pub text_pages: HashSet<PathBuf>,
    /// Files whose start was already read to check whether they are text, so none is read twice.
    pub text_previews_read: HashSet<PathBuf>,
    pub path_type: PathType,

    // Kept in fyndyr.db
    pub icon_size: IconSize,
    pub entry_hover_path: Option<PathBuf>,

    pub list_id: Id,
    pub list_scroll: ScrollWindow,
    pub icon_id: Id,
    pub icon_scroll: ScrollWindow,

    // Background listings: the latest request, whether it is running, and which folder `file_system_entries` lists
    pub folder_load: Generation,
    pub column_load: Generation,
    pub is_loading_folder: bool,
    pub listed_folder: Option<PathBuf>,

    pub host_ip: String,
    pub host_connections: HashMap<String, HostConnection>,
    pub login_dialog_state: Option<LoginDialogState>,
    // Last user name that logged in to each host (by IP), this session
    pub last_usernames: HashMap<String, String>,

    pub key_login_after_trust: Option<Host>,
    pub is_refreshing_host: bool,
    pub host_hover_ip: Option<String>,
    pub drives_load: Generation,

    pub unmounted_drives: Vec<Drive>,
    // One at a time
    pub disk_action: Option<DiskAction>,

    pub erase_sheet: Option<EraseSheet>,

    pub device_roots: DeviceRoots,

    pub first_aid_sheet: Option<FirstAidSheet>,

    pub devices: Vec<NetworkDevice>,
    pub network_column_widths: ColumnWidths<DevicesSortColumn>,
    pub is_refreshing_network: bool,
    pub network_hover: bool,
    pub network_scan: Generation,
    pub network_scroll: ScrollWindow,

    pub trash_hover: bool,
    // For the Trash's picture; kept current instead of looked up when drawn
    pub trash_is_empty: bool,

    pub info_overlay: Option<InfoOverlay>,
    pub info_sections: InfoSections,
    pub info_load: Generation,

    pub sort_entry_state: SortState<EntriesSortColumn>,
    pub sort_device_state: SortState<DevicesSortColumn>,

    pub context_menu_state: Option<ContextMenuState>,
    // Folder for the open menu's New Folder, New File and Paste when it isn't `operation_folder`:
    // the empty space of an earlier column in column view
    pub context_menu_folder: Option<PathBuf>,

    pub context_menu_action_pending: bool,
    pub rename_state: Option<RenameState>,
    // Just created; rename starts once its listing arrives, so no row is focused before it is shown.
    pub pending_rename: Option<PendingRename>,

    pub clipboard: Option<TaggedEntries>,

    pub jobs: Jobs,
    pub shutdown: crate::services::shutdown::Shutdown,

    pub toasts: Toasts,

    pub confirm_dialog: Option<ConfirmDialog>,
    /// The About Fyndyr window is open.
    pub about_open: bool,

    pub drag_state: Option<DragState>,
    // 0 is before the first favorite
    pub favorite_drop_index: Option<usize>,
    pub mouse_button_down: bool,

    pub narrow_selection_to: Option<FileSystemEntry>,

    pub favorite_drop_into: Option<usize>,
    // Follows `favorite_drop_index`, but can stay open while dropping into a folder
    pub favorite_gap: Option<usize>,
    // The hovered folder, or the folder containing the hovered file
    pub hover_drop_folder: Option<PathBuf>,

    pub list_hover: bool,

    pub path_segment_hover: Option<PathBuf>,

    pub drive_hover: Option<String>,

    pub autoscroll: Option<f32>,
    pub autoscroll_column: Option<Id>,

    pub search: SearchState,

    pub schema: Schema,
    // Last layout written to fyndyr.db, so only changes are written
    pub saved_layout: Option<UiLayout>,

    pub settings: Settings,
    // settings.toml; None (tests, headless models) keeps changes for this run only
    pub settings_path: Option<PathBuf>,
    // Running under Hyprland, which gives windows no close button (decided once, at startup)
    pub show_window_controls: bool,
    pub active_modifiers: Modifiers,
    pub cursor_position: Point,
    pub window_size: Size,
    // Selections are Fyndyr blue only while focused; headless tests and the first frame start focused.
    pub window_focused: bool,
    // The size is saved once resizing settles
    pub window_resized_at: Option<Instant>,

    // For the footer; None if unknown
    pub available_space: Option<u64>,
}

impl Fyndyr {
    /// Creates a temporary model from the settings; app startup supplies persistence.
    pub fn new(settings: &Settings) -> Self {
        Self {
            settings: settings.clone(),
            search: SearchState::new(settings.search_scope),
            ..Default::default()
        }
    }

    /// Checks only for presentation; worker guards also resolve aliases before writes.
    pub fn is_trash_location(&self) -> bool {
        self.file_system.is_local()
            && (self.selected_sidebar == SidebarSelection::Trash
                || crate::services::trash_protection::TrashProtection::for_current_user()
                    .contains(self.operation_folder()))
    }

    pub fn active_connection(&self) -> Option<&HostConnection> {
        self.host_connections.get(&self.host_ip)
    }

    pub fn active_connection_mut(&mut self) -> Option<&mut HostConnection> {
        self.host_connections.get_mut(&self.host_ip)
    }

    pub fn active_host(&self) -> Option<&Host> {
        self.active_connection().map(|c| c.host())
    }

    /// Returns the host of a sidebar item, from its connection.
    pub fn sidebar_host(&self, item: &HostSidebarItem) -> Host {
        match self.host_connections.get(&item.ip) {
            Some(connection) => connection.host().clone(),
            None if item.is_local() => Host::local(),
            None => Host {
                name: item.label.clone(),
                ip: item.ip.clone(),
                ..Default::default()
            },
        }
    }

    /// Returns the login dialog to show in place of the shown host's drives, if any.
    pub fn host_login_dialog(&self) -> Option<&LoginDialogState> {
        self.login_dialog_state
            .as_ref()
            .filter(|dialog| dialog.host.ip == self.host_ip)
    }

    pub fn local_host(&self) -> Host {
        self.sidebar_host(&self.local_host_item)
    }

    /// Remembers a folder's actual contents, including hidden and read-only items.
    /// The view never probes the disk, and emptiness is never inferred from a filtered or search list.
    pub fn remember_folder_contents(
        &mut self,
        path: &std::path::Path,
        entries: &[FileSystemEntry],
    ) {
        if self.folder_emptiness.len() >= 4096 {
            self.folder_emptiness.clear();
        }
        let empty = !entries
            .iter()
            .any(|entry| entry.path.parent() == Some(path));
        self.folder_emptiness
            .insert((self.file_system.id(), path.to_path_buf()), empty);
    }

    pub fn folder_is_known_empty(&self, path: &std::path::Path) -> bool {
        self.folder_emptiness
            .get(&(self.file_system.id(), path.to_path_buf()))
            .copied()
            .unwrap_or(false)
    }

    /// Returns the folder that commands operate on.
    /// In column view, opening a child column makes it the target without discarding the columns to its left.
    pub fn operation_folder(&self) -> &std::path::Path {
        // A menu on the empty space of an earlier column works in that column's folder
        if let Some(folder) = &self.context_menu_folder {
            return folder;
        }
        if self.path_type == crate::ui::path::path_type::PathType::Column
            && !self.search.is_active()
        {
            if let Some(column) = self.directory_columns.last() {
                return &column.path;
            }
        }
        &self.active_entry.path
    }

    /// Returns whether the current folder is being listed and nothing of it is shown yet.
    pub fn is_folder_loading(&self) -> bool {
        self.is_loading_folder && self.listed_folder.as_ref() != Some(&self.active_entry.path)
    }

    /// Leaves the folder view; answers to listings still running are dropped.
    pub fn stop_folder_loads(&mut self) {
        self.folder_load.advance();
        self.column_load.advance();
        self.is_loading_folder = false;
    }

    pub fn clear_info_overlays(&mut self) {
        // Stats still being gathered belong to an overlay that is gone
        self.info_load.advance();
        self.info_overlay = None;
        self.info_sections = InfoSections::default();
        self.context_menu_state = None;
    }
}

impl Default for Fyndyr {
    fn default() -> Self {
        Self {
            favorites: Vec::new(),
            local_host_item: HostSidebarItem::default(),
            trash_item: TrashSidebarItem::default(),
            selected_sidebar: SidebarSelection::Favorite(0), // Home
            remote_hosts: Vec::new(),
            favorite_hover_index: None,

            file_system: Arc::new(FileSystemLocal::new()),
            file_system_entries: Vec::new(),
            folder_emptiness: HashMap::new(),
            folder_icon_checks: Default::default(),
            icon_rasters: Default::default(),
            forward_history: ForwardHistory::default(),
            active_entry: FileSystemEntry::default(),
            anchor_entry: None,
            selected_entries: HashSet::new(),
            directory_columns: Vec::new(),
            column_strip: ColumnStrip::default(),
            select_first_column: None,
            column_view_widths: Vec::new(),
            preview_column: None,
            column_resize_state: None,
            list_column_widths: ColumnWidths::default(),
            sidebar_width: SidebarWidth::default(),
            expanded_entries: HashSet::new(),
            image_cache: HashMap::new(),
            image_previews_requested: HashSet::new(),
            image_previews_failed: HashSet::new(),

            text_cache: HashMap::new(),
            page_texts: HashMap::new(),
            text_pages: HashSet::new(),
            text_previews_read: HashSet::new(),
            path_type: PathType::default(),
            icon_size: IconSize::default(),
            entry_hover_path: None,
            list_id: Id::unique(),
            list_scroll: ScrollWindow::default(),
            icon_id: Id::unique(),
            icon_scroll: ScrollWindow::default(),
            folder_load: Generation::default(),
            column_load: Generation::default(),
            is_loading_folder: false,
            listed_folder: None,

            host_ip: "127.0.0.1".to_string(),
            host_connections: HashMap::new(),
            login_dialog_state: None,
            last_usernames: HashMap::new(),
            key_login_after_trust: None,
            is_refreshing_host: false,
            host_hover_ip: None,
            drives_load: Generation::default(),
            unmounted_drives: Vec::new(),
            disk_action: None,
            erase_sheet: None,
            device_roots: DeviceRoots::default(),
            first_aid_sheet: None,

            devices: Vec::new(),
            is_refreshing_network: false,
            network_hover: false,
            network_scan: Generation::default(),
            network_scroll: ScrollWindow::default(),
            network_column_widths: ColumnWidths::default(),

            trash_hover: false,
            trash_is_empty: true,

            info_overlay: None,
            info_sections: InfoSections::default(),
            info_load: Generation::default(),

            sort_entry_state: SortState::<EntriesSortColumn>::default(),
            sort_device_state: SortState::<DevicesSortColumn>::default(),

            context_menu_state: None,
            context_menu_folder: None,
            context_menu_action_pending: false,

            clipboard: None,
            jobs: Jobs::default(),
            shutdown: crate::services::shutdown::Shutdown::default(),
            toasts: Toasts::default(),
            confirm_dialog: None,
            about_open: false,
            rename_state: None,
            pending_rename: None,

            drag_state: None,
            favorite_drop_index: None,
            mouse_button_down: false,
            narrow_selection_to: None,
            favorite_drop_into: None,
            favorite_gap: None,
            hover_drop_folder: None,
            list_hover: false,
            path_segment_hover: None,
            drive_hover: None,
            autoscroll: None,
            autoscroll_column: None,

            search: SearchState::default(),

            schema: Schema::default(),
            saved_layout: None,

            settings: Settings::default(),
            settings_path: None,
            show_window_controls: false,
            active_modifiers: Modifiers::default(),
            cursor_position: Point::ORIGIN,
            window_size: DEFAULT_WINDOW_SIZE,
            window_focused: true,
            window_resized_at: None,
            available_space: None,
        }
    }
}

impl Debug for Fyndyr {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        f.debug_struct("Fyndyr")
            .field("selected_sidebar", &self.selected_sidebar)
            .field("active_entry", &self.active_entry)
            .field("host_ip", &self.host_ip)
            .field("remote_hosts", &self.remote_hosts)
            .field("settings", &self.settings)
            .finish()
    }
}
