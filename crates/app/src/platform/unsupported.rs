//! Placeholder so the app still compiles on platforms without a backend yet.

use std::sync::Arc;

use mirilla_core::{
    CaptureError, CaptureRequest, CaptureSession, DisplayId, DisplayInfo, Frame, FrameOutput,
    ScreenCapturer,
};
use winit::window::{Window, WindowAttributes};

struct Unsupported;

impl ScreenCapturer for Unsupported {
    fn displays(&self) -> Result<Vec<DisplayInfo>, CaptureError> {
        Err(CaptureError::Backend("this OS is not supported yet".into()))
    }
    fn screenshot(&self, _: DisplayId) -> Result<Frame, CaptureError> {
        Err(CaptureError::Backend("this OS is not supported yet".into()))
    }
    fn start(
        &self,
        _: CaptureRequest,
        _: FrameOutput,
    ) -> Result<Box<dyn CaptureSession>, CaptureError> {
        Err(CaptureError::Backend("this OS is not supported yet".into()))
    }
}

pub fn capturer() -> Arc<dyn ScreenCapturer> {
    Arc::new(Unsupported)
}

pub fn overlay_attributes(attrs: WindowAttributes) -> WindowAttributes {
    attrs
}

pub fn prepare_overlay(_window: &Window) {}

pub fn indicator_attributes(attrs: WindowAttributes) -> WindowAttributes {
    attrs
}

pub fn set_window_alpha(_window: &Window, _alpha: f64) {}

pub fn round_corners(_window: &Window, _radius: f64) {}

pub fn work_area(display_bounds: mirilla_core::Rect) -> mirilla_core::Rect {
    display_bounds
}

pub fn window_id(_window: &Window) -> Option<u64> {
    None
}

pub struct AlphaSurface;

impl AlphaSurface {
    pub fn new(_window: &Window) -> Option<Self> {
        None
    }

    pub fn show(&self, _width: u32, _height: u32, _rgba: &[u8]) {}
}

pub fn raise_above_floating(_window: &Window) {}

pub const PERMISSION_HINT: &str = "";

pub fn os_prompts_for_permission() -> bool {
    false
}

pub fn show_error(_title: &str, _message: &str, _permission: bool) {}

pub fn show_warning(_title: &str, _message: &str) {}

pub fn last_region() -> Option<mirilla_core::Rect> {
    None
}

pub fn remember_region(_region: mirilla_core::Rect) {}
