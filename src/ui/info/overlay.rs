use crate::ui::favorite::info::FavoriteInfo;
use crate::ui::host::info::{DriveInfo, HostInfo};
use crate::ui::info::section::InfoSection;
use crate::ui::network::info::NetworkInfo;
use crate::ui::path::info::PathInfo;
use crate::ui::trash::info::TrashInfo;
use crate::utils::get_os_trash;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub enum InfoOverlay {
    Favorite(FavoriteInfo),
    Host(HostInfo),
    /// One of a host's volumes (the host toolbar's Info).
    Drive(DriveInfo),
    Network(NetworkInfo),
    Trash(TrashInfo),
    Path(PathInfo),
}

impl InfoOverlay {
    /// Returns the info sections for this overlay.
    pub fn supports_section(&self, section: InfoSection) -> bool {
        matches!(
            (self, section),
            (Self::Favorite(_), InfoSection::General)
                | (Self::Favorite(_), InfoSection::Preview)
                | (Self::Favorite(_), InfoSection::Sharing)
                | (Self::Path(_), InfoSection::General)
                | (Self::Path(_), InfoSection::More)
                | (Self::Path(_), InfoSection::Preview)
                | (Self::Path(_), InfoSection::Sharing)
                | (Self::Host(_), InfoSection::General)
                | (Self::Host(_), InfoSection::Preview)
                | (Self::Drive(_), InfoSection::General)
                | (Self::Drive(_), InfoSection::More)
                | (Self::Drive(_), InfoSection::Preview)
                | (Self::Network(_), InfoSection::General)
                | (Self::Network(_), InfoSection::Preview)
                | (Self::Trash(_), InfoSection::General)
                | (Self::Trash(_), InfoSection::More)
                | (Self::Trash(_), InfoSection::Preview)
        )
    }

    /// Returns the folders whose stats are needed.
    pub fn stats_path(&self) -> Option<PathBuf> {
        match self {
            Self::Favorite(info) => Some(info.entry.path.clone()),
            Self::Host(_) | Self::Drive(_) | Self::Network(_) => None,
            Self::Trash(_) => Some(get_os_trash()),
            Self::Path(info) => {
                if info.entry.is_real_dir() {
                    // Stats only apply to directories, not links to them
                    Some(info.entry.path.clone())
                } else {
                    None
                }
            }
        }
    }
}
