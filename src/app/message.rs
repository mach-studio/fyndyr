use crate::file_systems::entry::FileSystemEntry;
use crate::file_systems::operations::FsResult;
use crate::hosts::credentials::Secret;
use crate::hosts::disk_actions::{CommandOutcome, DiskAction};
use crate::hosts::drive::Drive;
use crate::hosts::erase::{EraseFormat, EraseRequest, EraseScheme};
use crate::hosts::host::Host;
use crate::hosts::login_dialog_state::LoginAttempt;
use crate::hosts::network_device::NetworkDevice;
use crate::hosts::remote_session::RemoteSession;
use crate::hosts::ssh_connect::ConnectError;
use crate::services::file_ops::execute::TransferReport;
use crate::services::file_ops::progress::JobProgress;
use crate::services::operations::folder_stats::results::FolderStatsResults;
use crate::services::persistence::cache::kind::CacheKind;
use crate::services::persistence::cache::load::CacheLoad;
use crate::services::rename_target::RenameTarget;
use crate::services::search::query::{SearchMode, SearchOutcome, SearchScope};
use crate::ui::context_menu::target::ContextMenuTarget;
use crate::ui::favorite::sidebar_item::FavoriteSidebarItem;
use crate::ui::host::sidebar_item::HostSidebarItem;
use crate::ui::hover::event::HoverEvent;
use crate::ui::hover::target::HoverTarget;
use crate::ui::info::overlay::InfoOverlay;
use crate::ui::info::section::InfoSection;
use crate::ui::network::sort_column::DevicesSortColumn;
use crate::ui::path::icon::size::IconSize;
use crate::ui::path::list::sort_column::EntriesSortColumn;
use crate::ui::path::path_type::PathType;
use crate::ui::table::rows::{ScrollWindow, ScrolledTable};
use crate::ui::trash::sidebar_item::TrashSidebarItem;
use iced::event::Event;
use iced::Size;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub enum Message {
    FavoritePressed {
        index: usize,
    },
    FavoriteReleased {
        index: usize,
    },

    FavoriteDragMoved {
        index: usize,
        y: f32,
    },

    FavoriteGapHovered {
        index: usize,
    },

    FavoriteGapReleased {
        index: usize,
    },

    FavoritesDragExited,
    RemoveFavorite {
        item: FavoriteSidebarItem,
    },
    RemoveRemoteHost {
        item: HostSidebarItem,
    },

    EntryPressed {
        entry: FileSystemEntry,
    },
    EntryReleased {
        entry: FileSystemEntry,
    },

    ListReleased,

    ListDragMoved {
        y: f32,
    },

    AutoScroll,

    TrashReleased,

    PathSegmentReleased {
        path: PathBuf,
    },

    ToggleExpanded {
        entry: FileSystemEntry,
    },
    OpenEntry {
        entry: FileSystemEntry,
    },
    ColumnEntryPressed {
        index: usize,
        entry: FileSystemEntry,
    },
    NewFile,
    NewFolder,

    NewWindow,
    CopyItem,
    PasteItem,
    Duplicate,

    // Compresses the selection, or just `entry` (the right-clicked item) if it isn't selected
    Compress {
        entry: FileSystemEntry,
    },
    StartListColumnResize {
        column: EntriesSortColumn,
    },
    StartColumnResize {
        index: usize,
    },
    StartSidebarResize,

    RefreshHost {
        host: Host,
    },
    HostDrivesLoaded {
        generation: u64,
        ip: String,
        drives: Vec<Drive>,
    },
    SelectDrive {
        drive: Drive,
    },
    OpenDrive {
        drive: Drive,
    },

    Disk(DiskMessage),
    ConnectHost,
    ConnectionResult {
        host: Host,
        attempt: LoginAttempt,
        result: Result<RemoteSession, ConnectError>,
    },
    UpdateLoginUsername {
        username: String,
    },
    UpdateLoginPassword {
        // Never shown by `Debug`, since messages may be logged
        password: Secret,
    },

    RefreshNetwork,
    NetworkDiscovery,
    NetworkDeviceFound {
        generation: u64,
        device: NetworkDevice,
    },
    NetworkDiscoveryComplete {
        generation: u64,
    },
    StartNetworkColumnResize {
        column: DevicesSortColumn,
    },

    RefreshTrash {
        item: TrashSidebarItem,
    },

    StartRename {
        target: RenameTarget,
    },
    RenameChanged {
        text: String,
    },
    CommitRename,
    CancelRename,

    Job(JobMessage),

    DismissToast {
        id: u64,
    },
    ConfirmDialogAccepted,
    ConfirmDialogCancelled,

    CloseLoginDialog,

    // Tries SSH keys first, then asks in the login dialog
    LoginToHost {
        host: Host,
    },

    Info(InfoMessage),

    OpenContextMenu {
        target: ContextMenuTarget,
    },
    OpenContextSubMenu {
        index: usize,
    },

    CloseContextSubMenu,
    CloseContextMenu,

    // Closes the menu (sub-menu and highlight included), then runs the item's action
    ContextMenuAction {
        action: Box<Message>,
    },

    Search(SearchMessage),

    Trash,
    EmptyTrash,

    // The selection frozen when the context menu opened, never re-read from later UI state
    RestoreTrash {
        paths: Vec<PathBuf>,
    },

    SortEntries {
        column: EntriesSortColumn,
    },

    // From Sort By in a context menu: keeps the direction if already sorted by this column, as Finder does
    SortEntriesBy {
        column: EntriesSortColumn,
    },
    SortDevices {
        column: DevicesSortColumn,
    },

    SetIconSize {
        size: IconSize,
    },

    // Ctrl+= / Ctrl+- in icon view: one size up or down
    StepIconSize {
        bigger: bool,
    },

    GoBack,

    GoForward,

    GoUp,

    // Keeps the sidebar's width for the next show
    ToggleSidebar,

    OpenPath {
        path: PathBuf,
    },
    FolderIconsLoaded {
        epoch: u64,
        results: Vec<(PathBuf, Option<bool>)>,
    },
    /// The icon view's icons, drawn in the background for this slot size.
    IconRastersLoaded {
        slot: crate::ui::path::icon::raster::SlotPixels,
        icons: Vec<(crate::ui::icons::Icon, iced::widget::image::Handle)>,
    },
    /// The window's scale (the system's, without the app's zoom).
    WindowScaleKnown {
        factor: f32,
    },

    FolderListed {
        generation: u64,
        path: PathBuf,
        result: FsResult<Vec<FileSystemEntry>>,
    },
    ColumnListed {
        generation: u64,
        path: PathBuf,
        result: FsResult<Vec<FileSystemEntry>>,
    },
    AvailableSpaceLoaded {
        path: PathBuf,
        bytes: Option<u64>,
    },
    TogglePathType {
        mode: PathType,
    },

    ColumnScrolled {
        id: iced::widget::Id,
        window: ScrollWindow,
    },
    ColumnStripScrolled {
        id: iced::widget::Id,
        offset: f32,
        width: f32,
    },
    ColumnDragMoved {
        id: iced::widget::Id,
        y: Option<f32>,
    },
    ColumnReleased {
        id: iced::widget::Id,
    },

    TableScrolled {
        table: ScrolledTable,
        window: ScrollWindow,
    },

    Hover {
        target: HoverTarget,
        event: HoverEvent,
    },

    CacheLoaded {
        load: CacheLoad,
    },
    CacheLoadFailed {
        kind: CacheKind,
        error: String,
    },
    ImagePreviewFailed {
        path: PathBuf,
        error: String,
    },

    MutationFinished {
        id: u64,
        title: &'static str,
        context: crate::ui::jobs::state::JobContext,
        result: FsResult<crate::message_handlers::mutations::MutationResult>,
    },
    Event {
        event: Event,
    },
    WindowResized {
        size: Size,
    },
    ExitProgram,
    Shutdown(ShutdownMessage),

    OpenAbout,

    CloseAbout,

    NotImplemented {
        free_text: String,
    },
}

/// Disk Utility's actions on the host view's selected volume.
#[derive(Clone, Debug)]
pub enum DiskMessage {
    /// First Aid: asks, then checks.
    FirstAid {
        drive: Drive,
    },
    /// `fsck -n` finished; ignored unless `generation` matches the open sheet.
    FirstAidFinished {
        generation: u64,
        result: Result<CommandOutcome, String>,
    },
    /// Done, Escape, or Cmd/Ctrl+. on a finished results sheet.
    FirstAidDismiss,
    Run {
        action: DiskAction,
        drive: Drive,
    },
    Finished {
        action: DiskAction,
        drive: Drive,
        /// The "Unmounting..." toast to take down.
        notice: u64,
        result: Result<CommandOutcome, String>,
    },
    Info {
        drive: Drive,
    },
    /// Erase: opens the sheet for the volume.
    Erase {
        drive: Drive,
    },

    EraseName(String),
    EraseFormat(EraseFormat),
    EraseScheme(EraseScheme),
    EraseCancel,
    /// The sheet's Erase button: asks once more.
    EraseSubmit,
    EraseFinished {
        request: EraseRequest,
        /// The "Erasing..." toast to take down.
        notice: u64,
        result: Result<CommandOutcome, String>,
    },
}

/// Copies, moves and deletes running in the background.
#[derive(Clone, Debug)]
pub enum JobMessage {
    Progress { id: u64, progress: JobProgress },
    Finished { id: u64, report: TransferReport },
    Cancel { id: u64 },
}

/// The Get Info overlays.
#[derive(Clone, Debug)]
pub enum InfoMessage {
    TrashDetails {
        generation: u64,
        path: PathBuf,
        result: FsResult<crate::services::trash_restore::TrashDetails>,
    },
    Open {
        overlay: InfoOverlay,
    },
    ToggleSection {
        section: InfoSection,
    },
    /// Folder sizes counted so far.
    Progress {
        generation: u64,
        results: FolderStatsResults,
    },
    Finished {
        generation: u64,
        result: FsResult<FolderStatsResults>,
    },
    Close,
    /// A remote host's details arrived for its open Get Info popup.
    HostLoaded {
        generation: u64,
        remote: String,
        values: std::collections::HashMap<&'static str, String>,
    },
}

/// The search field and its results.
#[derive(Clone, Debug)]
pub enum SearchMessage {
    Changed {
        search_text: String,
    },
    Choose {
        mode: SearchMode,
    },
    /// The debounced search may start; `generation` is the keystroke id from `SearchState::arm_debounce`.
    Commit {
        generation: u64,
    },
    ScopeChanged {
        scope: SearchScope,
    },
    /// Results found so far.
    Batch {
        generation: u64,
        entries: Vec<FileSystemEntry>,
    },
    Done {
        generation: u64,
        outcome: SearchOutcome,
    },
    /// The search field's clear button: clears the text and keeps typing.
    Clear,
    /// Clears the search and returns to the folder view.
    Close,
    /// Cmd/Ctrl+F: focuses the toolbar search field.
    Focus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShutdownMessage {
    KeepOpen,
    Wait,
    CancelJobs,
}
