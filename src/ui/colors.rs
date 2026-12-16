use iced::Color;

pub struct FyndyrColor;

impl FyndyrColor {
    pub const FYNDYR_BLUE: Color = Color::from_rgb8(0x00, 0x80, 0xff);
    pub const FOLDER_BLUE: Color = Color::from_rgb8(0x00, 0xcc, 0xff);

    pub const RED: Color = Color::from_rgb8(0xff, 0x00, 0x00);
    pub const YELLOW: Color = Color::from_rgb8(0xff, 0xff, 0x00);
    pub const GREEN: Color = Color::from_rgb8(0x00, 0xff, 0x00);

    pub const WHITE: Color = Color::from_rgb8(0xff, 0xff, 0xff);
    pub const PLATINUM: Color = Color::from_rgb8(0xe2, 0xe2, 0xe2);
    pub const DARK_GRAY: Color = Color::from_rgb8(0x20, 0x20, 0x20);
    pub const BLACK: Color = Color::from_rgb8(0x00, 0x00, 0x00);

    // Darker than the neon primaries so they stay readable on light backgrounds
    pub const DARK_RED: Color = Color::from_rgb8(0xcc, 0x1f, 0x1a);
    pub const AMBER: Color = Color::from_rgb8(0x9e, 0x66, 0x00);
    pub const DARK_GREEN: Color = Color::from_rgb8(0x16, 0x80, 0x38);

    pub const OFF_WHITE: Color = Color::from_rgb8(0xf1, 0xf1, 0xf1);
    pub const CHARCOAL: Color = Color::from_rgb8(0x1e, 0x1e, 0x1e);

    pub const TRANSPARENT: Color = Color::from_rgba8(0x00, 0x00, 0x00, 0.0);
}
