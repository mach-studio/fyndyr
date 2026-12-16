use crate::ui::icons::{
    Icon, APP_STORE_ICON, AUDIO_ICON, CONFIG_ICON, DOCUMENT_ICON, FILE_ICON, FOLDER_ICON,
    FONT_FILE_ICON, IMAGE_ICON, PDF_ICON, SOURCE_CODE_ICON, SPREADSHEET_ICON, TEXT_ICON,
    VIDEO_ICON, ZIP_ICON,
};
use std::fmt::{Display, Formatter, Result};
use std::path::Path;

/// The kind of a file system entry.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Application,
    Archive,
    Audio,
    Config,
    Document,
    File,
    Folder,
    Font,
    Icon,
    Image,
    Markup,
    Pdf,
    // An executable `#!` script (see `executable`)
    Script,
    Source,
    Spreadsheet,
    Text,
    Video,
    // Catch-all for unknown extensions
    Other(String),
}

impl Kind {
    /// Returns the kind of a local path, looking on disk to find folders.
    pub fn from_path(path: &Path) -> Self {
        if path.is_dir() {
            return Kind::Folder;
        }
        Self::from_extension(path)
    }

    /// Returns the kind of a file from its extension alone.
    pub fn from_extension(path: &Path) -> Self {
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        if extension.is_empty() {
            // A File is a path without an extension that isn't a folder
            return Kind::File;
        }

        match extension.as_str() {
            "AppImage" | "flatpak" | "flatpakref" | "snap" | "dmg" | "deb" | "udeb" | "rpm"
            | "apk" | "zst" => Kind::Application,
            "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" => Kind::Archive,
            "mp3" | "wav" | "flac" | "aac" | "ogg" | "wma" | "m4a" => Kind::Audio,
            "config" | "cfg" | "conf" | "ini" | "json" | "yml" | "yaml" | "toml" | "props"
            | "properties" | "git" | "gitconfig" | "gitignore" => Kind::Config,
            "doc" | "docx" | "pages" | "odt" | "rtf" => Kind::Document,
            "ttf" | "otf" | "woff" | "woff2" => Kind::Font,
            "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff" => Kind::Image,
            "ico" => Kind::Icon,
            "html" | "htm" | "xhtml" | "md" | "css" => Kind::Markup,
            "pdf" => Kind::Pdf,
            "c" | "cpp" | "h" | "hpp" | "java" | "js" | "ts" | "rs" | "py" | "sh" | "sql" => {
                Kind::Source
            }
            "csv" | "xls" | "xlsx" | "numbers" | "ods" => Kind::Spreadsheet,
            "txt" => Kind::Text,
            "mp4" | "avi" | "mkv" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "3gp" | "mpg" => {
                Kind::Video
            }
            _ => Kind::Other(extension),
        }
    }

    /// Returns the glyph for this kind.
    pub fn char_icon(&self) -> char {
        match self {
            Kind::Application => APP_STORE_ICON,
            Kind::Archive => ZIP_ICON,
            Kind::Audio => AUDIO_ICON,
            Kind::Config => CONFIG_ICON,
            Kind::Document => DOCUMENT_ICON,
            Kind::Folder => FOLDER_ICON,
            Kind::Font => FONT_FILE_ICON,
            Kind::Icon => APP_STORE_ICON,
            Kind::Image => IMAGE_ICON,
            Kind::Markup => SOURCE_CODE_ICON,
            Kind::Pdf => PDF_ICON,
            Kind::Script => SOURCE_CODE_ICON,
            Kind::Source => SOURCE_CODE_ICON,
            Kind::Spreadsheet => SPREADSHEET_ICON,
            Kind::Text => TEXT_ICON,
            Kind::Video => VIDEO_ICON,
            // Catch-all for File and unknown extensions
            _ => FILE_ICON,
        }
    }

    /// Returns the icon for this kind.
    pub fn icon(&self) -> Icon {
        match self {
            Kind::Application => Icon::Application,
            Kind::Archive => Icon::Archive,
            Kind::Audio => Icon::Audio,
            Kind::Config => Icon::Config,
            Kind::Document => Icon::Document,
            Kind::File => Icon::File,
            Kind::Folder => Icon::PlainFolder,
            Kind::Font => Icon::File,
            Kind::Icon => Icon::Application,
            Kind::Image => Icon::Image,
            Kind::Markup => Icon::Source,
            Kind::Pdf => Icon::Pdf,
            Kind::Script => Icon::Source,
            Kind::Source => Icon::Source,
            Kind::Spreadsheet => Icon::Spreadsheet,
            Kind::Text => Icon::Text,
            Kind::Video => Icon::Video,
            Kind::Other(_) => Icon::File,
        }
    }

    /// Returns the generic fallback icon used when a file cannot be rendered.
    pub fn fallback_icon(&self) -> Icon {
        Icon::File
    }

    pub fn is_image(&self) -> bool {
        matches!(self, Kind::Image | Kind::Icon)
    }

    pub fn is_ascii(&self) -> bool {
        matches!(
            self,
            Kind::Text | Kind::Markup | Kind::Source | Kind::Config
        )
    }
}

impl Display for Kind {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match self {
            Kind::Other(ext) => write!(f, "{} file", ext),
            _ => write!(f, "{:?}", self),
        }
    }
}

impl Ord for Kind {
    fn cmp(&self, b: &Self) -> std::cmp::Ordering {
        self.to_string()
            .to_ascii_lowercase()
            .cmp(&b.to_string().to_ascii_lowercase())
    }
}

impl PartialOrd for Kind {
    fn partial_cmp(&self, b: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(b))
    }
}
