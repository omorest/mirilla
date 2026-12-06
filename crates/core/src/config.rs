use crate::render::{Color, rgb};

/// User-tunable settings. Kept platform-independent so every frontend reads the same values.
#[derive(Debug, Clone)]
pub struct ShareConfig {
    pub fps: u32,
    pub show_cursor: bool,
    /// Colour of the selection outline and the "sharing" border.
    pub accent: Color,
    /// Dark surface for the floating menu and secondary buttons (e.g. cancel).
    pub surface: Color,
    /// Opacity (0..1) of the accent-coloured fill inside the selection rectangle.
    pub selection_tint: f32,
    /// Thickness of the "sharing" border around the region, in logical points.
    pub border_thickness: f64,
    /// Corner radius of the selection, the "sharing" border and the move/resize veil,
    /// in logical points (the inner edge of the border; the outer edge adds its thickness).
    pub corner_radius: f64,
    /// Brightness of the screen outside the selection while selecting (0..1).
    pub overlay_dim: f32,
    /// Smallest region (logical points, each side) accepted as a selection.
    pub min_selection: f64,
    /// Max output window size as a fraction of the display.
    pub max_output_fraction: f64,
    /// Background shown around the image when the output window's aspect differs.
    pub letterbox: Color,
    /// Let the backend present frames straight into the output window when it can
    /// (no CPU copies). Disable to force the portable CPU renderer.
    pub zero_copy: bool,
    /// Keep the shared window on screen (normally it's parked off-screen, 2px visible,
    /// like other region-sharing tools do — call apps still capture it).
    pub show_output_window: bool,
    /// Opacity of the accent veil over the region while moving/resizing it.
    pub editor_opacity: f64,
    /// Pen used by the Draw tool.
    pub pen: crate::annotate::Pen,
    /// Start with drawings fading away (`true`) or staying until cleared (`false`).
    /// Toggled from the floating menu (pin / timer button).
    pub draw_fade: bool,
    /// With fading on, how long a stroke stays before fading out.
    pub draw_fade_after: std::time::Duration,
}

impl Default for ShareConfig {
    fn default() -> Self {
        Self {
            fps: 30,
            show_cursor: true,
            accent: rgb(0x8B, 0x5C, 0xF6), // violet
            surface: rgb(0x1C, 0x1A, 0x27),
            selection_tint: 0.18,
            border_thickness: 3.0,
            corner_radius: 10.0,
            overlay_dim: 0.45,
            min_selection: 24.0,
            max_output_fraction: 0.6,
            letterbox: rgb(0x18, 0x18, 0x1B),
            zero_copy: true,
            show_output_window: false,
            editor_opacity: 0.3,
            pen: crate::annotate::Pen {
                color: rgb(0xF4, 0x3F, 0x5E), // rose: stands out on most content
                width: 4.0,
            },
            draw_fade: true,
            draw_fade_after: std::time::Duration::from_secs(10),
        }
    }
}
