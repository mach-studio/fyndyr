//! Keeps the icon view's finished icons (see `ui::path::icon::raster`) prepared in the background for the current tile size and scale.
use crate::app::{message::Message, model::Fyndyr};
use crate::services::background::on_thread;
use crate::ui::icons::Icon;
use crate::ui::path::icon::raster::{rasterize, SlotPixels, GRID_ICONS};
use iced::widget::image::Handle as ImageHandle;
use iced::Task;

/// Returns the current icon view tile slot, in device pixels.
pub fn current_slot(model: &Fyndyr) -> SlotPixels {
    let tile = model.icon_size.tile();
    SlotPixels::of(
        tile.thumb_width,
        tile.thumb_height,
        model.icon_rasters.scale(model.settings.scale_factor),
    )
}

/// Starts preparing the icons for the current slot, unless ready or in progress.
/// Done regardless of view, so switching to icon view finds them ready.
pub fn load(model: &mut Fyndyr) -> Task<Message> {
    if model.shutdown.is_active() || !model.icon_rasters.knows_window_scale() {
        return Task::none();
    }
    let Some(slot) = model.icon_rasters.wanted(current_slot(model)) else {
        return Task::none();
    };
    model.icon_rasters.start(slot);
    Task::perform(
        async move {
            on_thread(move || rasterize(GRID_ICONS, slot))
                .await
                .unwrap_or_default()
        },
        move |icons| Message::IconRastersLoaded { slot, icons },
    )
}

pub fn loaded(slot: SlotPixels, icons: Vec<(Icon, ImageHandle)>, model: &mut Fyndyr) {
    model.icon_rasters.finish(slot, icons);
}
