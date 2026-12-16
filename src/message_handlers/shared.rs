use crate::app::message::Message;
use crate::app::model::Fyndyr;
use crate::file_systems::kind::Kind;
use crate::file_systems::operations::{FileSystem, PreviewRead, MAX_IMAGE_PREVIEW_BYTES};
use crate::ui::path::icon::thumbnail::{inspect, Thumbnail};
use iced::widget::image::Handle as ImageHandle;
use iced::Task;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use sysinfo::Disks;

/// Looks up the free space for the current folder off the UI thread (local folders only).
pub fn load_available_space(model: &mut Fyndyr) -> Task<Message> {
    if !model.file_system.is_local() {
        model.available_space = None;
        return Task::none();
    }
    let path = model.active_entry.path.clone();
    Task::perform(
        {
            let path = path.clone();
            async move { available_space(&path) }
        },
        move |bytes| Message::AvailableSpaceLoaded { path, bytes },
    )
}

/// Returns the free bytes on the volume holding `path`: the disk with the longest matching mount point.
pub fn available_space(path: &Path) -> Option<u64> {
    let disks = Disks::new_with_refreshed_list().ok()?;
    disks
        .iter()
        .filter(|disk| path.starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().as_os_str().len())
        .map(|disk| disk.available_space())
}

pub fn available_space_loaded(
    path: PathBuf,
    bytes: Option<u64>,
    model: &mut Fyndyr,
) -> Task<Message> {
    if path == model.active_entry.path {
        model.available_space = bytes;
    }
    Task::none()
}

/// Loads a thumbnail in the background.
pub async fn get_image_handle(
    fs: Arc<dyn FileSystem>,
    path: PathBuf,
) -> Result<(PathBuf, Thumbnail), String> {
    if !Kind::from_path(&path).is_image() {
        return Err(format!("Not an image: {}", path.display()));
    }

    let bytes = fs
        .read_preview(&path, PreviewRead::Whole(MAX_IMAGE_PREVIEW_BYTES))
        .map_err(|e| format!("Failed to read {}: {:#?}", path.display(), e))?;

    if bytes.is_empty() {
        return Err(format!("Empty file: {}", path.display()));
    }

    // Records its size and transparency for the icon view shadow, once
    let (pixels, opaque) = inspect(&bytes).unzip();
    let thumbnail = Thumbnail {
        handle: ImageHandle::from_bytes(bytes),
        pixels,
        opaque: opaque.unwrap_or(false),
    };

    Ok((path, thumbnail))
}
