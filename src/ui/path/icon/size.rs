/// One of the icon view's sizes. Medium is the original size (64-pixel folders); others scale every part of a tile.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum IconSize {
    ExtraSmall,
    Small,
    #[default]
    Medium,
    Large,
    ExtraLarge,
}

impl IconSize {
    /// Returns all sizes, smallest first.
    pub const ALL: [IconSize; 5] = [
        IconSize::ExtraSmall,
        IconSize::Small,
        IconSize::Medium,
        IconSize::Large,
        IconSize::ExtraLarge,
    ];

    /// Returns a folder's icon size in pixels (Medium: 64).
    pub fn pixels(self) -> u32 {
        match self {
            IconSize::ExtraSmall => 32,
            IconSize::Small => 48,
            IconSize::Medium => 64,
            IconSize::Large => 96,
            IconSize::ExtraLarge => 128,
        }
    }

    /// Returns the slider step: 0 (Extra Small) to 4 (Extra Large).
    pub fn step(self) -> u8 {
        Self::ALL.iter().position(|&s| s == self).unwrap_or(2) as u8
    }

    /// Returns the size at a slider step, clamped to the ends.
    pub fn from_step(step: u8) -> Self {
        Self::ALL[(step as usize).min(Self::ALL.len() - 1)]
    }

    /// Returns the step nearest a size in pixels.
    pub fn nearest(pixels: f32) -> Self {
        if !pixels.is_finite() {
            return IconSize::default();
        }
        Self::ALL
            .into_iter()
            .min_by(|a, b| {
                let da = (a.pixels() as f32 - pixels).abs();
                let db = (b.pixels() as f32 - pixels).abs();
                da.total_cmp(&db)
            })
            .unwrap_or_default()
    }

    /// Returns the next size up, or `None` at the largest.
    pub fn bigger(self) -> Option<Self> {
        let index = Self::ALL.iter().position(|&s| s == self)?;
        Self::ALL.get(index + 1).copied()
    }

    /// Returns the next size down, or `None` at the smallest.
    pub fn smaller(self) -> Option<Self> {
        let index = Self::ALL.iter().position(|&s| s == self)?;
        index.checked_sub(1).map(|i| Self::ALL[i])
    }

    /// Returns the scale relative to Medium (1.0).
    pub fn scale(self) -> f32 {
        self.pixels() as f32 / IconSize::Medium.pixels() as f32
    }

    /// Returns the sizes of a tile's parts at this icon size.
    pub fn tile(self) -> TileMetrics {
        let s = self.scale();
        TileMetrics {
            folder_icon: 64.0 * s,
            file_icon: 48.0 * s,
            link_badge: (16.0 * s).max(10.0),
            thumb_width: 200.0 * s,
            thumb_height: 80.0 * s,
            // Never narrower than a short name needs
            min_item_width: (200.0 * s + 40.0).max(120.0),
            item_height: 80.0 * s + 40.0,
        }
    }
}

/// Sizes of one icon view tile's parts, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileMetrics {
    pub folder_icon: f32,
    pub file_icon: f32,
    /// The arrow on a link's icon.
    pub link_badge: f32,
    /// The slot an image thumbnail (or icon) is centered in.
    pub thumb_width: f32,
    pub thumb_height: f32,
    /// Tiles are widened from this to fill a row.
    pub min_item_width: f32,
    pub item_height: f32,
}
