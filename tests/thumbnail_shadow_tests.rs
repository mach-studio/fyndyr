//! Image thumbnails in icon view get a soft drop shadow like text-page.svg's, hugging the drawn picture.
//! Pictures with transparency get none. Uses the real view, drawn headlessly in software, reading screenshot pixels.
use fyndyr::app::message::Message;
use fyndyr::app::model::Fyndyr;
use fyndyr::app::update::update;
use fyndyr::app::view::view;
use fyndyr::ui::path::icon::thumbnail::{fitted_size, inspect, shadow_room_below, shadowed_fit};
use fyndyr::ui::path::path_type::PathType;
use iced::advanced::renderer::{Headless, Settings as RendererSettings, Style};
use iced::advanced::widget::operation::{Outcome, Text};
use iced::advanced::widget::Operation;
use iced::{mouse, Color, Event, Rectangle, Size};
use iced_runtime::user_interface::{Cache, UserInterface};
use std::fs;
use std::path::Path;
use std::sync::Once;

const WINDOW: Size = Size::new(1440.0, 900.0);

static DATA_HOME: Once = Once::new();

fn sandbox() -> tempfile::TempDir {
    let tmp = env!("CARGO_TARGET_TMPDIR");
    DATA_HOME.call_once(|| {
        let data = Path::new(tmp).join("thumbnail-shadow-data");
        fs::create_dir_all(&data).unwrap();
        std::env::set_var("XDG_DATA_HOME", data);
    });
    tempfile::tempdir_in(tmp).unwrap()
}

/// Returns a `width` by `height` PNG, solid red or with a transparent pixel.
fn png(width: u32, height: u32, transparent: bool) -> Vec<u8> {
    let mut picture =
        ::image::RgbaImage::from_pixel(width, height, ::image::Rgba([220, 30, 30, 255]));
    if transparent {
        picture.put_pixel(0, 0, ::image::Rgba([220, 30, 30, 0]));
    }
    let mut out = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut out, ::image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

struct Shot {
    pixels: Vec<u8>,
    width: u32,
    /// Returns where each file's name is drawn.
    labels: Vec<(Rectangle, String)>,
}

impl Shot {
    fn rgb(&self, x: f32, y: f32) -> [i32; 3] {
        let i = ((y as u32 * self.width + x as u32) * 4) as usize;
        [
            self.pixels[i] as i32,
            self.pixels[i + 1] as i32,
            self.pixels[i + 2] as i32,
        ]
    }

    fn label(&self, name: &str) -> Rectangle {
        self.labels
            .iter()
            .find(|(_, t)| t == name)
            .unwrap_or_else(|| panic!("{name} is shown"))
            .0
    }
}

/// Opens `dir` in icon view and takes a screenshot.
fn shoot(dir: &Path) -> Shot {
    shoot_theme(dir, "FyndyrDark")
}

fn shoot_theme(dir: &Path, theme: &str) -> Shot {
    let mut renderer = futures::executor::block_on(<iced::Renderer as Headless>::new(
        RendererSettings::default(),
        Some("software"),
    ))
    .unwrap();
    let mut model = Fyndyr {
        window_size: WINDOW,
        path_type: PathType::Icon,
        ..Fyndyr::default()
    };
    model.settings.theme_name = theme.to_string();
    let mut queue = vec![Message::OpenPath {
        path: dir.to_path_buf(),
    }];
    while let Some(message) = queue.pop() {
        let task = update(&mut model, message);
        if let Some(mut stream) = iced_runtime::task::into_stream(task) {
            use futures::StreamExt;
            futures::executor::block_on(async {
                while let Some(action) = stream.next().await {
                    if let iced_runtime::Action::Output(message) = action {
                        queue.push(message);
                    }
                }
            });
        }
    }
    let mut cache = Cache::new();
    for _ in 0..2 {
        let mut ui = UserInterface::build(view(&model), WINDOW, cache, &mut renderer);
        let mut bus = iced::advanced::shell::Bus::new();
        let _ = ui.update(
            &iced::window::Headless,
            &iced::advanced::shell::Waker::noop(),
            &[Event::Window(iced::window::Event::RedrawRequested(
                std::time::Instant::now(),
            ))],
            mouse::Cursor::Unavailable,
            &mut renderer,
            &mut bus,
        );
        ui.draw(
            &mut renderer,
            &model.settings.theme(),
            &Style {
                text_color: Color::WHITE,
            },
            mouse::Cursor::Unavailable,
        );
        cache = ui.into_cache();
        let messages = bus.into_iter().collect::<Vec<Message>>();
        for message in messages {
            let task = update(&mut model, message);
            if let Some(mut stream) = iced_runtime::task::into_stream(task) {
                use futures::StreamExt;
                let mut next = Vec::new();
                futures::executor::block_on(async {
                    while let Some(action) = stream.next().await {
                        if let iced_runtime::Action::Output(message) = action {
                            next.push(message);
                        }
                    }
                });
                for message in next {
                    let _ = update(&mut model, message);
                }
            }
        }
    }
    let mut ui = UserInterface::build(view(&model), WINDOW, cache, &mut renderer);
    struct Texts(Vec<(Rectangle, String)>);
    impl Operation for Texts {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn text(
            &mut self,
            _id: Option<&iced::advanced::widget::Id>,
            bounds: Rectangle,
            text: &mut dyn Text,
        ) {
            self.0.push((bounds, text.text().into_owned()));
        }
        fn finish(&self) -> Outcome<()> {
            Outcome::None
        }
    }
    let mut texts = Texts(Vec::new());
    ui.operate(&renderer, &mut texts);
    ui.draw(
        &mut renderer,
        &model.settings.theme(),
        &Style {
            text_color: Color::WHITE,
        },
        mouse::Cursor::Unavailable,
    );
    let _ = Cache::new();
    let pixels = renderer.screenshot(
        Size::new(WINDOW.width as u32, WINDOW.height as u32),
        1.0,
        Color::WHITE,
    );
    Shot {
        pixels,
        width: WINDOW.width as u32,
        labels: texts.0,
    }
}

/// Returns how much darker than the background a pixel is, summed over its colors.
fn darkness(shot: &Shot, background: [i32; 3], x: f32, y: f32) -> i32 {
    let p = shot.rgb(x, y);
    (0..3).map(|c| background[c] - p[c]).sum()
}

fn folder(files: &[(&str, u32, u32, bool)]) -> tempfile::TempDir {
    let dir = sandbox();
    for (name, w, h, transparent) in files {
        fs::write(dir.path().join(name), png(*w, *h, *transparent)).unwrap();
    }
    dir
}

/// Returns the slot of the tile named `name`: 200 x 80 at the default icon size, centered above the name.
fn slot(shot: &Shot, name: &str) -> Rectangle {
    let label = shot.label(name);
    Rectangle {
        x: label.center_x() - 100.0,
        y: label.y - 80.0,
        width: 200.0,
        height: 80.0,
    }
}

#[test]
fn fitted_sizes_keep_the_shape_of_the_picture() {
    let slot = Size::new(200.0, 80.0);
    assert_eq!(
        fitted_size(Size::new(400, 800), slot),
        Size::new(40.0, 80.0)
    );
    assert_eq!(
        fitted_size(Size::new(800, 200), slot),
        Size::new(200.0, 50.0)
    );
    assert_eq!(fitted_size(Size::new(50, 50), slot), Size::new(80.0, 80.0));
    assert_eq!(fitted_size(Size::new(10, 40), slot), Size::new(20.0, 80.0));
    assert_eq!(
        fitted_size(Size::new(1600, 400), slot),
        Size::new(200.0, 50.0)
    );
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn transparency_is_found_when_the_thumbnail_is_loaded() {
    assert_eq!(inspect(&png(4, 3, false)), Some((Size::new(4, 3), true)));
    assert_eq!(inspect(&png(4, 3, true)), Some((Size::new(4, 3), false)));
}

#[test]
fn the_shadow_room_below_is_the_blur_and_the_offset() {
    assert!(close(shadow_room_below(80.0), 7.5));

    assert!(close(shadow_room_below(160.0), 15.0));
}

#[test]
fn shadowed_pictures_are_fitted_into_the_slot_less_the_room_below() {
    let slot = Size::new(200.0, 80.0);
    let inner_height = slot.height - shadow_room_below(slot.height);

    assert!(inner_height >= 70.0, "{inner_height}");

    let (fit, top) = shadowed_fit(Size::new(400, 800), slot);
    assert!(close(fit.height, inner_height) && close(fit.width, inner_height / 2.0));
    assert!(close(top, 0.0));

    let (fit, _) = shadowed_fit(Size::new(1000, 250), slot);
    assert!(close(fit.width, slot.width) && close(fit.height, slot.width / 4.0));

    let (fit, _) = shadowed_fit(Size::new(400, 200), slot);
    assert!(close(fit.height, inner_height) && close(fit.width, inner_height * 2.0));

    let (fit, top_square) = shadowed_fit(Size::new(150, 150), slot);
    assert!(close(fit.width, inner_height) && close(fit.height, inner_height));
    assert!(close(top, top_square));

    assert_eq!(
        shadowed_fit(Size::new(10, 20), slot),
        shadowed_fit(Size::new(400, 800), slot)
    );
    assert_eq!(
        shadowed_fit(Size::new(4000, 8000), slot),
        shadowed_fit(Size::new(400, 800), slot)
    );

    let (fit, top) = shadowed_fit(Size::new(1000, 250), slot);
    assert!(close(top, (inner_height - fit.height) / 2.0));
}

/// Checks no shadow reaches the name under `name`'s tile: the row right below the slot is clear
/// (a drop shadow fades with distance, so if the top of the name row is clear, the rest is too).
fn assert_name_row_clear(shot: &Shot, background: [i32; 3], name: &str) {
    let label = shot.label(name);
    let slot = slot(shot, name);
    let is_background = |x: f32, y: f32| darkness(shot, background, x, y) <= 3;
    let y = slot.y + slot.height;
    let mut x = label.x;
    while x < label.x + label.width {
        if !is_background(x, y) {
            let (mut l, mut r) = (x, x);
            while l > label.x && !is_background(l - 1.0, y) {
                l -= 1.0;
            }
            while r < label.x + label.width - 1.0 && !is_background(r + 1.0, y) {
                r += 1.0;
            }
            let glyph = l > label.x && r < label.x + label.width - 1.0 && r - l < 20.0;
            assert!(glyph, "{name}: shadow in the name row at ({x}, {y})");
            x = r;
        }
        x += 1.0;
    }
}

fn check_shadows(shot: &Shot, theme: &str) {
    let background = shot.rgb(1300.0, 800.0);
    for (name, w, h) in [
        ("portrait.png", 100, 200),
        ("landscape.png", 400, 100),
        ("square.png", 150, 150),
    ] {
        let slot = slot(shot, name);
        let (fitted, top) = shadowed_fit(Size::new(w, h), slot.size());
        let left = slot.center_x() - fitted.width / 2.0;
        let bottom = slot.y + top + fitted.height;

        let under = darkness(shot, background, slot.center_x(), bottom + 2.0);
        assert!(under > 4, "{name} in {theme}: shadow under it ({under})");

        assert!(under < 120, "{name} in {theme}: shadow is light ({under})");

        if fitted.width < slot.width - 60.0 {
            let beside = darkness(shot, background, left - 20.0, bottom + 2.0);
            assert!(
                beside < under / 2,
                "{name} in {theme}: no shadow beside it ({beside} vs {under})"
            );
        }
        assert_name_row_clear(shot, background, name);
    }

    let slot = slot(shot, "clear.png");

    let under = darkness(
        shot,
        background,
        slot.center_x(),
        slot.y + slot.height + 1.0,
    );
    assert!(under <= 3, "clear.png in {theme}: no shadow ({under})");
    assert_name_row_clear(shot, background, "clear.png");
}

const FILES: [(&str, u32, u32, bool); 4] = [
    ("portrait.png", 100, 200, false),
    ("landscape.png", 400, 100, false),
    ("square.png", 150, 150, false),
    ("clear.png", 150, 150, true),
];

#[test]
fn opaque_thumbnails_get_a_shadow_that_stays_above_the_name() {
    let dir = folder(&FILES);
    check_shadows(&shoot(dir.path()), "FyndyrDark");
}

#[test]
fn thumbnails_get_their_shadow_in_fyndyr_light_too() {
    let dir = folder(&FILES);
    check_shadows(&shoot_theme(dir.path(), "FyndyrLight"), "FyndyrLight");
}
