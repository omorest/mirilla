//! The contract every OS backend implements.
//!
//! The app only talks to `dyn ScreenCapturer`; it never knows whether frames come from
//! ScreenCaptureKit (macOS), Windows Graphics Capture or PipeWire/X11 (Linux).

use std::fmt;
use std::sync::Arc;

pub use raw_window_handle::RawWindowHandle;

use crate::frame::{Frame, FrameSink};
use crate::geometry::{Rect, Size};

/// Where a capture session sends its frames.
pub enum FrameOutput {
    /// Portable path: pixels are pushed to a sink on a backend thread and the app draws them
    /// (CPU copy + software render). Every backend must support it.
    Pixels(Arc<dyn FrameSink>),
    /// Zero-copy path: the backend displays frames straight into this native window
    /// (GPU surface → window, the CPU never touches the pixels). Only valid when
    /// [`ScreenCapturer::supports_window_output`] is true. Must be passed on the UI thread.
    Window(RawWindowHandle),
}

pub type DisplayId = u32;

#[derive(Debug, Clone, PartialEq)]
pub struct DisplayInfo {
    pub id: DisplayId,
    /// Position and size in global logical points (OS desktop coordinates, origin top-left).
    pub bounds: Rect,
    /// Physical pixels per logical point (2.0 on Retina).
    pub scale: f64,
    pub is_primary: bool,
}

impl DisplayInfo {
    pub fn pixel_size(&self) -> (u32, u32) {
        (
            (self.bounds.width * self.scale).round() as u32,
            (self.bounds.height * self.scale).round() as u32,
        )
    }

    /// The display's own coordinate space: origin (0,0), same size.
    pub fn local_bounds(&self) -> Rect {
        Rect::from_origin_size(
            Default::default(),
            Size::new(self.bounds.width, self.bounds.height),
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CaptureRequest {
    pub display: DisplayId,
    /// Region to capture in **display-local** logical points.
    pub region: Rect,
    pub fps: u32,
    pub show_cursor: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    /// The user hasn't granted screen-recording permission.
    PermissionDenied(String),
    DisplayNotFound(DisplayId),
    /// Anything the OS API reported.
    Backend(String),
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PermissionDenied(m) => write!(f, "screen recording permission denied: {m}"),
            Self::DisplayNotFound(id) => write!(f, "display {id} not found"),
            Self::Backend(m) => write!(f, "capture backend error: {m}"),
        }
    }
}

impl std::error::Error for CaptureError {}

/// A running capture. Dropping it stops the capture: there is no other way to stop it.
pub trait CaptureSession: Send {
    /// Move/resize the captured region without restarting (if the backend supports it).
    fn set_region(&mut self, region: Rect) -> Result<(), CaptureError>;
    /// Windows of **this app** that must appear in the capture even though the app is
    /// otherwise excluded (e.g. the drawing overlay, so the call sees annotations).
    /// Ids are the platform window ids (macOS: `windowNumber`). Replaces the previous list.
    /// A backend that can't do it must return an error, never pretend it worked.
    fn set_visible_windows(&mut self, ids: &[u64]) -> Result<(), CaptureError>;
}

/// Screen capture backend for one OS.
///
/// Implementations must **exclude this app's own windows** from screenshots and streams,
/// so the selection overlay, output window and border never show up in what's shared.
pub trait ScreenCapturer: Send + Sync {
    fn displays(&self) -> Result<Vec<DisplayInfo>, CaptureError>;

    /// Full-resolution still of a display (used as the selection overlay background).
    fn screenshot(&self, display: DisplayId) -> Result<Frame, CaptureError>;

    /// Whether [`FrameOutput::Window`] (zero-copy presentation) is available.
    fn supports_window_output(&self) -> bool {
        false
    }

    /// Start streaming `request.region` into `output`. Call from the UI thread.
    fn start(
        &self,
        request: CaptureRequest,
        output: FrameOutput,
    ) -> Result<Box<dyn CaptureSession>, CaptureError>;

    /// Pick the display to work on: the primary one, else the first.
    fn primary_display(&self) -> Result<DisplayInfo, CaptureError> {
        let displays = self.displays()?;
        displays
            .iter()
            .find(|d| d.is_primary)
            .or(displays.first())
            .cloned()
            .ok_or(CaptureError::Backend("no displays available".into()))
    }
}
