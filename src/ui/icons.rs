use crate::app::message::Message;
use crate::file_systems::entry::FileSystemEntry;
use crate::hosts::drive::Drive;
use crate::hosts::network_device::NetworkDevice;
use crate::utils::get_os_trash;
use dirs::{audio_dir, desktop_dir, document_dir, download_dir, home_dir, picture_dir, video_dir};
use iced::widget::svg::{Handle as SvgHandle, Svg};
use iced::{Element, Length, Widget};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// Semantic icon variant, independent of which SVG file in assets/icons/ draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    App,
    Host,
    Network,

    NvmeDrive,
    InternalDrive,
    ExternalDrive,

    Desktop,
    DesktopEmpty,
    Documents,
    DocumentsEmpty,
    Downloads,
    DownloadsEmpty,
    HomeFolder,
    Library,
    LibraryEmpty,
    Movies,
    MoviesEmpty,
    Music,
    MusicEmpty,
    Pictures,
    PicturesEmpty,
    Projects,
    ProjectsEmpty,
    Public,
    PublicEmpty,
    Trash,
    TrashEmpty,
    PlainFolder,
    PlainFolderEmpty,

    File,
    Application,
    Archive,
    Config,
    Audio,
    Document,
    Image,
    Pdf,
    Source,
    Spreadsheet,
    Text,
    /// A text file's page in icon view (see `ui::path::icon::text_page`).
    TextPage,
    Video,
}

macro_rules! svg_handle {
    ($name:ident, $file:literal) => {
        pub static $name: LazyLock<SvgHandle> = LazyLock::new(|| {
            SvgHandle::from_memory(include_bytes!(concat!("../../assets/icons/", $file)))
        });
    };
}

svg_handle!(FYNDYR_HANDLE, "fyndyr.svg");
svg_handle!(HOST_HANDLE, "host.svg");
svg_handle!(NETWORK_HANDLE, "network.svg");
svg_handle!(HOME_HANDLE, "home.svg");
svg_handle!(DESKTOP_HANDLE, "desktop.svg");
svg_handle!(DESKTOP_EMPTY_HANDLE, "desktop-empty.svg");
svg_handle!(DOCUMENTS_HANDLE, "documents.svg");
svg_handle!(DOCUMENTS_EMPTY_HANDLE, "documents-empty.svg");
svg_handle!(DOWNLOADS_HANDLE, "downloads.svg");
svg_handle!(DOWNLOADS_EMPTY_HANDLE, "downloads-empty.svg");
svg_handle!(PLAIN_FOLDER_HANDLE, "plain-folder.svg");
svg_handle!(PLAIN_FOLDER_EMPTY_HANDLE, "plain-folder-empty.svg");
svg_handle!(LIBRARY_HANDLE, "library.svg");
svg_handle!(LIBRARY_EMPTY_HANDLE, "library-empty.svg");
svg_handle!(MOVIES_HANDLE, "movies.svg");
svg_handle!(MOVIES_EMPTY_HANDLE, "movies-empty.svg");
svg_handle!(MUSIC_HANDLE, "music.svg");
svg_handle!(MUSIC_EMPTY_HANDLE, "music-empty.svg");
svg_handle!(PICTURES_HANDLE, "pictures.svg");
svg_handle!(PICTURES_EMPTY_HANDLE, "pictures-empty.svg");
svg_handle!(PROJECTS_HANDLE, "projects.svg");
svg_handle!(PROJECTS_EMPTY_HANDLE, "projects-empty.svg");
svg_handle!(PUBLIC_HANDLE, "public.svg");
svg_handle!(PUBLIC_EMPTY_HANDLE, "public-empty.svg");
svg_handle!(TRASH_HANDLE, "trash.svg");
svg_handle!(TRASH_EMPTY_HANDLE, "trash-empty.svg");
svg_handle!(NVME_HANDLE, "nvme-drive.svg");
svg_handle!(INTERNAL_DRIVE_HANDLE, "internal-drive.svg");
svg_handle!(EXTERNAL_DRIVE_HANDLE, "external-drive.svg");
svg_handle!(FILE_HANDLE, "file.svg");
svg_handle!(APPLICATION_HANDLE, "application.svg");
svg_handle!(ARCHIVE_HANDLE, "archive.svg");
svg_handle!(AUDIO_HANDLE, "audio.svg");
svg_handle!(DOCUMENT_HANDLE, "document.svg");
svg_handle!(IMAGE_HANDLE, "image.svg");
svg_handle!(PDF_HANDLE, "pdf.svg");
svg_handle!(SPREADSHEET_HANDLE, "spreadsheet.svg");
svg_handle!(CONFIG_HANDLE, "config.svg");
svg_handle!(SOURCE_HANDLE, "source.svg");
svg_handle!(TEXT_HANDLE, "text.svg");
svg_handle!(TEXT_PAGE_HANDLE, "text-page.svg");
svg_handle!(VIDEO_HANDLE, "video.svg");

impl Icon {
    /// Returns this icon's handle, always with the same id so iced's caches recognize it across frames.
    pub fn svg_handle(self) -> &'static SvgHandle {
        let handle: &'static LazyLock<SvgHandle> = match self {
            Self::App => &FYNDYR_HANDLE,
            Self::Host => &HOST_HANDLE,
            Self::Network => &NETWORK_HANDLE,
            Self::HomeFolder => &HOME_HANDLE,
            Self::Desktop => &DESKTOP_HANDLE,
            Self::DesktopEmpty => &DESKTOP_EMPTY_HANDLE,
            Self::Documents => &DOCUMENTS_HANDLE,
            Self::DocumentsEmpty => &DOCUMENTS_EMPTY_HANDLE,
            Self::Downloads => &DOWNLOADS_HANDLE,
            Self::DownloadsEmpty => &DOWNLOADS_EMPTY_HANDLE,
            Self::Library => &LIBRARY_HANDLE,
            Self::LibraryEmpty => &LIBRARY_EMPTY_HANDLE,
            Self::Movies => &MOVIES_HANDLE,
            Self::MoviesEmpty => &MOVIES_EMPTY_HANDLE,
            Self::Music => &MUSIC_HANDLE,
            Self::MusicEmpty => &MUSIC_EMPTY_HANDLE,
            Self::Projects => &PROJECTS_HANDLE,
            Self::ProjectsEmpty => &PROJECTS_EMPTY_HANDLE,
            Self::Pictures => &PICTURES_HANDLE,
            Self::PicturesEmpty => &PICTURES_EMPTY_HANDLE,
            Self::Public => &PUBLIC_HANDLE,
            Self::PublicEmpty => &PUBLIC_EMPTY_HANDLE,
            Self::Trash => &TRASH_HANDLE,
            Self::TrashEmpty => &TRASH_EMPTY_HANDLE,
            Self::PlainFolder => &PLAIN_FOLDER_HANDLE,
            Self::PlainFolderEmpty => &PLAIN_FOLDER_EMPTY_HANDLE,
            Self::NvmeDrive => &NVME_HANDLE,
            Self::InternalDrive => &INTERNAL_DRIVE_HANDLE,
            Self::ExternalDrive => &EXTERNAL_DRIVE_HANDLE,
            Self::Application => &APPLICATION_HANDLE,
            Self::Archive => &ARCHIVE_HANDLE,
            Self::Config => &CONFIG_HANDLE,
            Self::Audio => &AUDIO_HANDLE,
            Self::Document => &DOCUMENT_HANDLE,
            Self::Image => &IMAGE_HANDLE,
            Self::Pdf => &PDF_HANDLE,
            Self::Source => &SOURCE_HANDLE,
            Self::Spreadsheet => &SPREADSHEET_HANDLE,
            Self::Text => &TEXT_HANDLE,
            Self::TextPage => &TEXT_PAGE_HANDLE,
            Self::Video => &VIDEO_HANDLE,
            Self::File => &FILE_HANDLE,
        };
        handle
    }

    /// Returns the SVG widget for this icon.
    pub fn svg(self) -> Svg<'static> {
        Svg::new(self.svg_handle().clone())
    }

    /// Renders this icon at an explicit width and height.
    pub fn view(
        self,
        width: impl Into<Length>,
        height: impl Into<Length>,
    ) -> Element<'static, Message> {
        self.svg().width(width).height(height).boxed()
    }
}

pub const LOCAL_HOST_ICON: char = '\u{f0aab}';
pub const REMOTE_HOST_ICON: char = '\u{f06f3}';
pub const PRINTER_HOST_ICON: char = '\u{f0a0b}';
pub const SCANNER_HOST_ICON: char = '\u{f06ab}';
pub const AUDIO_HOST_ICON: char = '\u{f00b0}';
pub const HTTP_HOST_ICON: char = '\u{f0e8}';
pub const UNKNOWN_HOST_ICON: char = '\u{f0c8a}';

pub const EXIT_ICON: char = '\u{f0159}';
pub const CLOSE_ICON: char = '\u{f0156}';
pub const ERROR_ICON: char = '\u{f0028}';
pub const INFO_ICON: char = '\u{f02fc}';
/// nf-md-dock_left: toggles the sidebar.
pub const SIDEBAR_ICON: char = '\u{f1916}';
pub const REFRESH_ICON: char = '\u{f021}';

pub const FIRST_AID_ICON: char = '\u{f04d9}'; // md-stethoscope
pub const MOUNT_ICON: char = '\u{f104b}'; // md-harddisk_plus
pub const UNMOUNT_ICON: char = '\u{f104c}'; // md-harddisk_remove
/// Erase: an external drive with an x badge at its lower left, like Disk Utility's (two stacked glyphs).
pub const ERASE_ICON: char = '\u{f0a0}'; // fa-hdd
pub const ERASE_BADGE_ICON: char = '\u{f0159}'; // md-close_circle
pub const EJECT_ICON: char = '\u{f01ea}'; // md-eject
pub const DRIVE_INFO_ICON: char = '\u{f02fd}'; // md-information_outline
pub const SEARCH_ICON: char = '\u{f002}';
pub const BACK_ARROW_ICON: char = '\u{efc3}';
pub const FORWARD_ARROW_ICON: char = '\u{edfb}';

pub const HOME_ICON: char = '\u{eb06}';
pub const DESKTOP_ICON: char = '\u{f01c4}';
pub const DOCUMENTS_ICON: char = '\u{ea7b}';
pub const DOWNLOADS_ICON: char = '\u{ebfc}';
pub const MUSIC_ICON: char = '\u{f001}';
pub const MOVIES_ICON: char = '\u{f008}';
pub const PICTURES_ICON: char = '\u{f03e}';
pub const PROJECTS_ICON: char = '\u{e20f}';
pub const NETWORK_ICON: char = '\u{f0002}';
pub const THEME_ICON: char = '\u{f050e}';
pub const FONT_ICON: char = '\u{e659}';
pub const ENTRY_FAVORITE_ICON: char = '\u{f114}';

pub const FOLDER_ICON: char = '\u{f07b}';
pub const FILE_ICON: char = '\u{f15b}';
pub const FOLDER_SEPARATOR_ICON: char = '\u{e602}';
/// Badge on a symbolic link's icon, like the arrow on a Finder alias.
pub const LINK_BADGE_ICON: char = '\u{f064}';

pub const IMAGE_ICON: char = '\u{f1c5}';
pub const VIDEO_ICON: char = '\u{f1c8}';
pub const AUDIO_ICON: char = '\u{f1c7}';
pub const ZIP_ICON: char = '\u{f1c6}';
pub const PDF_ICON: char = '\u{f1c1}';
pub const SOURCE_CODE_ICON: char = '\u{f1c9}';
pub const DOCUMENT_ICON: char = '\u{f1c2}';
pub const SPREADSHEET_ICON: char = '\u{f1c3}';
pub const TEXT_ICON: char = '\u{f15c}';
pub const CONFIG_ICON: char = '\u{f107b}';
pub const FONT_FILE_ICON: char = '\u{e659}';
pub const APP_STORE_ICON: char = '\u{f0bd}';

pub const LIST_VIEW_ICON: char = '\u{f03a}';
pub const ICON_VIEW_ICON: char = '\u{f11d9}';
pub const COLUMN_VIEW_ICON: char = '\u{f1491}';
pub const EXPANDED_ICON: char = '\u{eab4}';
pub const COLLAPSED_ICON: char = '\u{eab6}';
pub const RIGHT_ARROW_ICON: char = '\u{eb70}';

pub const SORT_ASC_ICON: char = '\u{f077}';
pub const SORT_DESC_ICON: char = '\u{f078}';
pub const GRIPPER_GRIP: char = '\u{f084e}';

pub const OPEN_FILE_ICON: char = '\u{f08e}';

/// nf-fa-folder_open: opens the selected volume on the host view.
pub const TRASH_FILE_ICON: char = '\u{f014}';
pub const COPY_FILE_ICON: char = '\u{f0c5}';
pub const PASTE_FILE_ICON: char = '\u{f0ea}';
pub const RENAME_FILE_ICON: char = '\u{f03eb}';
pub const GET_FILE_INFO_ICON: char = '\u{f449}';
pub const COMPRESS_FILE_ICON: char = '\u{f1c6}';
pub const DUPLICATE_FILE_ICON: char = '\u{f4c4}';
pub const NEW_FOLDER_ICON: char = '\u{ea80}';
pub const NEW_FILE_ICON: char = '\u{ea7f}';
pub const SORT_ICON: char = '\u{21C5}';

/// Marks the current choice in a context menu's sub-menu.
pub const CHECK_ICON: char = '\u{f00c}';

/// Which picture a folder gets, separate from loading it so tests can check the choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderKind {
    Home,
    Desktop,
    Documents,
    Downloads,
    Library,
    Movies,
    Music,
    Pictures,
    Projects,
    Public,
    Trash,
    TrashEmpty,
    PlainFolder,
}

impl FolderKind {
    /// Applies the exact-path and name rules used by entry icons, without disk reads.
    pub fn for_path(path: &Path, trash_is_empty: bool) -> Self {
        folder_kind(path, &OS_FOLDERS, trash_is_empty)
    }

    /// Returns this variant's `Icon`.
    pub fn icon(self, empty: bool) -> Icon {
        if empty {
            match self {
                Self::Desktop => Icon::DesktopEmpty,
                Self::Documents => Icon::DocumentsEmpty,
                Self::Downloads => Icon::DownloadsEmpty,
                Self::PlainFolder => Icon::PlainFolderEmpty,
                Self::Home => Icon::HomeFolder,
                Self::Library => Icon::LibraryEmpty,
                Self::Movies => Icon::MoviesEmpty,
                Self::Music => Icon::MusicEmpty,
                Self::Pictures => Icon::PicturesEmpty,
                Self::Projects => Icon::ProjectsEmpty,
                Self::Public => Icon::PublicEmpty,
                Self::Trash | Self::TrashEmpty => Icon::TrashEmpty,
            }
        } else {
            match self {
                Self::Desktop => Icon::Desktop,
                Self::Documents => Icon::Documents,
                Self::Downloads => Icon::Downloads,
                Self::PlainFolder => Icon::PlainFolder,
                Self::Home => Icon::HomeFolder,
                Self::Library => Icon::Library,
                Self::Movies => Icon::Movies,
                Self::Music => Icon::Music,
                Self::Pictures => Icon::Pictures,
                Self::Projects => Icon::Projects,
                Self::Public => Icon::Public,
                Self::Trash => Icon::Trash,
                Self::TrashEmpty => Icon::TrashEmpty,
            }
        }
    }
}

/// Paths of the folders with their own picture: the user's special folders and the Trash.
/// Looked up once, since finding them can mean reading a file; tests build their own.
#[derive(Debug, Clone, Default)]
pub struct KnownFolders {
    pub special: Vec<(PathBuf, FolderKind)>,
    pub trash: PathBuf,
}

impl KnownFolders {
    pub fn from_os() -> Self {
        let special = [
            (home_dir(), FolderKind::Home),
            (desktop_dir(), FolderKind::Desktop),
            (document_dir(), FolderKind::Documents),
            (download_dir(), FolderKind::Downloads),
            (audio_dir(), FolderKind::Music),
            (video_dir(), FolderKind::Movies),
            (picture_dir(), FolderKind::Pictures),
        ]
        .into_iter()
        .filter_map(|(path, kind)| Some((path?, kind)))
        .collect();
        Self {
            special,
            trash: get_os_trash(),
        }
    }
}

static OS_FOLDERS: LazyLock<KnownFolders> = LazyLock::new(KnownFolders::from_os);

// Other folders whose name says what they hold, matched ignoring case
const NAMED_FOLDERS: [(&str, FolderKind); 9] = [
    ("desktop", FolderKind::Desktop),
    ("documents", FolderKind::Documents),
    ("downloads", FolderKind::Downloads),
    ("library", FolderKind::Library),
    ("movies", FolderKind::Movies),
    ("music", FolderKind::Music),
    ("pictures", FolderKind::Pictures),
    ("projects", FolderKind::Projects),
    ("public", FolderKind::Public),
];

/// Returns a folder's picture: a special folder's (by exact path), the Trash's, a named folder's, or the plain folder.
/// No disk lookups.
pub fn folder_kind(path: &Path, known: &KnownFolders, trash_is_empty: bool) -> FolderKind {
    if let Some((_, kind)) = known.special.iter().find(|(folder, _)| folder == path) {
        return *kind;
    }
    if path == known.trash {
        return if trash_is_empty {
            FolderKind::TrashEmpty
        } else {
            FolderKind::Trash
        };
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_lowercase();
    NAMED_FOLDERS
        .iter()
        .find(|(folder, _)| name == *folder)
        .map_or(FolderKind::PlainFolder, |(_, kind)| *kind)
}

/// Returns an entry's image, using a cached emptiness result.
pub fn get_entry_icon_with_empty(
    entry: &FileSystemEntry,
    trash_is_empty: bool,
    folder_is_empty: bool,
    width: impl Into<Length>,
    height: impl Into<Length>,
) -> Element<'static, Message> {
    entry_icon(entry, trash_is_empty, folder_is_empty).view(width, height)
}

/// Returns an entry's icon, using a cached emptiness result.
pub fn entry_icon(entry: &FileSystemEntry, trash_is_empty: bool, folder_is_empty: bool) -> Icon {
    if entry.is_dir() {
        let kind = FolderKind::for_path(&entry.path, trash_is_empty);
        // Trash emptiness comes from its own state, not listing caches
        let empty = match kind {
            FolderKind::Trash => false,
            FolderKind::TrashEmpty => true,
            _ => folder_is_empty,
        };
        return kind.icon(empty);
    }

    entry.kind().icon()
}

pub fn drive_icon(drive: &Drive) -> Icon {
    match (
        drive.kind.as_str(),
        drive.drive_type.as_str(),
        drive.file_system.as_str(),
        drive.is_removable,
        drive.name.contains("nvme"),
    ) {
        (_, _, _, _, true) => Icon::NvmeDrive,
        (_, "Removable", _, _, _) => Icon::ExternalDrive,
        ("SSD" | "HDD", _, _, _, _) => Icon::InternalDrive,
        (_, _, _, true, _) => Icon::ExternalDrive,
        (_, _, _, false, _) => Icon::InternalDrive,
    }
}

pub fn get_network_device_icon(device: &NetworkDevice) -> char {
    match device.port {
        22 | 445 => REMOTE_HOST_ICON,
        515 | 631 | 9100 => PRINTER_HOST_ICON,
        80 | 8080 | 443 | 8443 => HTTP_HOST_ICON,
        7000 => AUDIO_HOST_ICON,
        8289 => SCANNER_HOST_ICON,
        _ => UNKNOWN_HOST_ICON,
    }
}
