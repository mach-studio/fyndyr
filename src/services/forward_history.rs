//! Session history holds the filesystem handle as well as the path, so identical
//! paths on two SFTP sessions are different locations.
use crate::app::model::Fyndyr;
use crate::file_systems::operations::FileSystem;
use crate::services::listing::{first_child_on_path, is_at_or_under};
use crate::services::rename_target::follow_rename;
use crate::ui::sidebar::selection::SidebarSelection;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone)]
pub struct Location {
    pub sidebar: SidebarSelection,
    pub host_ip: String,
    pub path: PathBuf,
    pub fs: Arc<dyn FileSystem>,
}

impl std::fmt::Debug for Location {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Location")
            .field("sidebar", &self.sidebar)
            .field("host", &self.host_ip)
            .field("path", &self.path)
            .field("filesystem", &self.fs.id())
            .finish()
    }
}

impl Location {
    pub fn of(model: &Fyndyr) -> Self {
        Self {
            sidebar: model.selected_sidebar.clone(),
            host_ip: model.host_ip.clone(),
            path: model.operation_folder().to_path_buf(),
            fs: model.file_system.clone(),
        }
    }

    pub fn same_place(&self, other: &Self) -> bool {
        if self.sidebar != other.sidebar || self.host_ip != other.host_ip {
            return false;
        }
        if matches!(
            self.sidebar,
            SidebarSelection::Favorite(..) | SidebarSelection::Trash
        ) {
            self.path == other.path && self.fs.id() == other.fs.id()
        } else {
            true
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ForwardHistory {
    back: Vec<Location>,
    forward: Vec<Location>,
}

impl ForwardHistory {
    pub fn record(&mut self, before: Location, after: &Location) {
        if !before.same_place(after) {
            self.back.push(before);
            // Limits retained SFTP sessions and paths
            if self.back.len() > 100 {
                self.back.remove(0);
            }
            self.forward.clear();
        }
    }

    /// Forgets every place on the removed host at `ip`, and any session kept for it.
    pub fn forget_host(&mut self, ip: &str) {
        self.back.retain(|place| place.host_ip != ip);
        self.forward.retain(|place| place.host_ip != ip);
    }

    pub fn can_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn can_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Forgets every place at or under the gone `folder`.
    pub fn forget_folder(&mut self, folder: &Path) {
        self.back
            .retain(|place| !is_at_or_under(&place.path, folder));
        self.forward
            .retain(|place| !is_at_or_under(&place.path, folder));
    }

    /// Handles a listing moving up because a folder is gone: drops that folder from history,
    /// and a duplicate of the place landed on at the top of Back.
    pub fn forget_missing_after_listing(&mut self, before: &Location, after: &Location) {
        if before.same_place(after) {
            return;
        }
        if before.host_ip != after.host_ip || before.fs.id() != after.fs.id() {
            return;
        }
        let Some(gone) = first_child_on_path(&after.path, &before.path) else {
            return;
        };
        self.forget_folder(&gone);
        if self
            .back
            .last()
            .is_some_and(|place| place.same_place(after))
        {
            self.back.pop();
        }
    }

    /// Moves paths inside a renamed folder along with it.
    pub fn follow_rename(&mut self, old: &Path, new: &Path) {
        for place in self.back.iter_mut().chain(self.forward.iter_mut()) {
            follow_rename(&mut place.path, old, new);
        }
    }

    /// Returns the places on Back, for tests.
    pub fn back(&self) -> &[Location] {
        &self.back
    }

    /// Returns the places on Forward, for tests.
    pub fn forward(&self) -> &[Location] {
        &self.forward
    }

    pub fn go_back(&mut self, current: Location) -> Option<Location> {
        let previous = self.back.pop()?;
        self.forward.push(current);
        Some(previous)
    }

    pub fn go_forward(&mut self, current: Location) -> Option<Location> {
        let next = self.forward.pop()?;
        self.back.push(current);
        Some(next)
    }
}
