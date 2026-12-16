use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::message_handlers::icon_rasters::current_slot;
use fyndyr::ui::icons::{FolderKind, Icon};
use fyndyr::ui::path::icon::raster::{rasterize, IconRasters, SlotPixels, GRID_ICONS};
use fyndyr::ui::path::icon::size::IconSize;
use iced::advanced::svg::Data as SvgData;
use iced::widget::image::Handle as ImageHandle;
use iced::widget::svg::Handle as SvgHandle;

#[test]
fn every_icon_keeps_one_artwork_handle() {
    for &icon in GRID_ICONS {
        let first = icon.svg_handle();
        assert_eq!(first.id(), icon.svg_handle().id(), "{icon:?}");
        // Ids come from the artwork's bytes, so a new handle finds iced's cached pictures
        let SvgData::Bytes(bytes) = first.data() else {
            panic!("{icon:?} isn't built in");
        };
        assert_eq!(SvgHandle::from_memory(bytes.clone()).id(), first.id());
    }
    assert_eq!(
        FolderKind::Documents.icon(true).svg_handle().id(),
        Icon::DocumentsEmpty.svg_handle().id()
    );
}

#[test]
fn every_folder_and_file_icon_is_drawn_ahead() {
    let mut shown: Vec<Icon> = [
        FolderKind::Home,
        FolderKind::Desktop,
        FolderKind::Documents,
        FolderKind::Downloads,
        FolderKind::Library,
        FolderKind::Movies,
        FolderKind::Music,
        FolderKind::Pictures,
        FolderKind::Projects,
        FolderKind::Public,
        FolderKind::Trash,
        FolderKind::TrashEmpty,
        FolderKind::PlainFolder,
    ]
    .into_iter()
    .flat_map(|folder| [folder.icon(false), folder.icon(true)])
    .collect();
    use fyndyr::file_systems::kind::Kind;
    shown.extend(
        [
            Kind::Application,
            Kind::Archive,
            Kind::Audio,
            Kind::Config,
            Kind::Document,
            Kind::File,
            Kind::Font,
            Kind::Icon,
            Kind::Image,
            Kind::Markup,
            Kind::Pdf,
            Kind::Script,
            Kind::Source,
            Kind::Spreadsheet,
            Kind::Text,
            Kind::Video,
            Kind::Other("xyz".into()),
        ]
        .iter()
        .map(Kind::icon),
    );
    // The .txt page isn't a Kind's icon (Get Info and list view use text.svg)
    shown.push(Icon::TextPage);
    for icon in shown {
        assert!(GRID_ICONS.contains(&icon), "{icon:?} isn't drawn ahead");
    }
}

#[test]
fn drawn_icons_fit_the_slot_and_are_not_blank() {
    let slot = SlotPixels {
        width: 200,
        height: 80,
    };
    let icons = rasterize(&[Icon::PlainFolder, Icon::Document], slot);
    assert_eq!(icons.len(), 2);
    for (icon, handle) in &icons {
        let ImageHandle::Rgba {
            width,
            height,
            pixels,
            ..
        } = handle
        else {
            panic!("{icon:?} isn't a picture in memory");
        };
        assert!(*width <= 200 && *height <= 80, "{icon:?}: {width}x{height}");
        assert!(
            *width == 200 || *height == 80,
            "{icon:?} fills the slot one way"
        );
        assert_eq!(pixels.len(), (*width * *height * 4) as usize);
        let painted = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 0)
            .count();
        assert!(painted > pixels.len() / 16, "{icon:?} is nearly blank");
    }
}

#[test]
fn finished_icons_keep_their_handles_until_the_slot_changes() {
    let small = SlotPixels {
        width: 200,
        height: 80,
    };
    let big = SlotPixels {
        width: 400,
        height: 160,
    };
    let mut rasters = IconRasters::default();
    assert_eq!(rasters.wanted(small), Some(small));
    rasters.start(small);
    assert_eq!(rasters.wanted(small), None, "already being made");

    rasters.finish(small, rasterize(&[Icon::PlainFolder], small));
    let first = rasters.get(Icon::PlainFolder, small).unwrap().id();
    assert_eq!(rasters.get(Icon::PlainFolder, small).unwrap().id(), first);
    assert_eq!(rasters.wanted(small), None, "ready");
    assert!(rasters.get(Icon::PlainFolder, big).is_none());

    assert_eq!(rasters.wanted(big), Some(big));
    rasters.start(big);

    rasters.finish(small, rasterize(&[Icon::Document], small));
    assert!(rasters.get(Icon::Document, small).is_none());
    rasters.finish(big, rasterize(&[Icon::PlainFolder], big));
    assert!(rasters.get(Icon::PlainFolder, small).is_none());
    assert!(rasters.get(Icon::PlainFolder, big).is_some());
}

#[test]
fn an_empty_batch_leaves_the_svgs_without_asking_again() {
    let slot = SlotPixels {
        width: 200,
        height: 80,
    };
    let mut rasters = IconRasters::default();
    rasters.start(slot);
    rasters.finish(slot, Vec::new());
    assert!(rasters.get(Icon::PlainFolder, slot).is_none());
    assert_eq!(rasters.wanted(slot), None);
}

#[test]
fn icons_are_made_for_the_window_scale_and_tile_size() {
    let mut model = Fyndyr {
        icon_size: IconSize::Medium,
        ..Fyndyr::default()
    };
    let _ = update(&mut model, Message::WindowScaleKnown { factor: 2.0 });
    let tile = IconSize::Medium.tile();
    let expected = SlotPixels::of(
        tile.thumb_width,
        tile.thumb_height,
        2.0 * model.settings.scale_factor,
    );
    assert_eq!(current_slot(&model), expected);

    assert_eq!(model.icon_rasters.wanted(expected), None);

    let icons = rasterize(&[Icon::Desktop], expected);
    let _ = update(
        &mut model,
        Message::IconRastersLoaded {
            slot: expected,
            icons,
        },
    );
    let id = model
        .icon_rasters
        .get(Icon::Desktop, expected)
        .unwrap()
        .id();
    assert_eq!(
        model
            .icon_rasters
            .get(Icon::Desktop, expected)
            .unwrap()
            .id(),
        id
    );
}

#[test]
fn nothing_is_drawn_ahead_before_the_scale_is_known() {
    let mut model = Fyndyr::default();
    let _ = update(&mut model, Message::ToggleSidebar);
    assert!(!model.icon_rasters.knows_window_scale());
    assert_eq!(
        model.icon_rasters.wanted(current_slot(&model)),
        Some(current_slot(&model))
    );
}
