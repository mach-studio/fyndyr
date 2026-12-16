use crate::ui::table::column::ColumnWidthLimits;

/// Default, narrowest and widest sidebar widths.
pub const SIDEBAR_WIDTH_LIMITS: ColumnWidthLimits = ColumnWidthLimits::new(180.0, 10.0, 400.0);

/// Width of the sidebar, and the edge drag in progress, if any.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidebarWidth {
    width: f32,
    /// Hidden for this session; `width` is kept for when it's shown again.
    hidden: bool,
    /// Cursor x and sidebar width when the drag started.
    resize: Option<(f32, f32)>,
}

impl Default for SidebarWidth {
    fn default() -> Self {
        Self {
            width: SIDEBAR_WIDTH_LIMITS.default,
            hidden: false,
            resize: None,
        }
    }
}

impl SidebarWidth {
    /// Returns the width to save and restore, unchanged while hidden.
    pub fn width(&self) -> f32 {
        self.width
    }

    /// Returns the space the sidebar takes; zero while hidden.
    pub fn layout_width(&self) -> f32 {
        if self.hidden {
            0.0
        } else {
            self.width
        }
    }

    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// Shows or hides the sidebar, keeping its width.
    pub fn toggle(&mut self) {
        self.hidden = !self.hidden;
        self.resize = None;
    }

    /// Sets the width, clamped to the limits; NaN is ignored.
    pub fn set_width(&mut self, width: f32) {
        if !width.is_finite() {
            return;
        }
        self.width = SIDEBAR_WIDTH_LIMITS.clamp(width);
    }

    pub fn start_resize(&mut self, cursor_x: f32) {
        self.resize = Some((cursor_x, self.width));
    }

    /// Follows the cursor while dragging the edge. Returns whether a resize is in progress.
    pub fn resize_to(&mut self, cursor_x: f32) -> bool {
        let Some((start_x, start_width)) = self.resize else {
            return false;
        };
        self.set_width(start_width + cursor_x - start_x);
        true
    }

    pub fn end_resize(&mut self) {
        self.resize = None;
    }

    pub fn is_resizing(&self) -> bool {
        self.resize.is_some()
    }
}
