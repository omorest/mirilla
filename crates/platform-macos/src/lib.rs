//! macOS backend: implements [`mirilla_core::ScreenCapturer`] with ScreenCaptureKit.
//!
//! Why ScreenCaptureKit:
//! - `sourceRect` crops **in the compositor**: we only receive the region's pixels, never the
//!   whole screen, so CPU/memory cost scales with the region, not the display.
//! - Our own app can be excluded from capture, so the output window never mirrors itself.
//! - Frames arrive as IOSurface-backed BGRA buffers that we read without conversion.
//!
//! Requires macOS 14+ and the "Screen & System Audio Recording" permission.

#![cfg(target_os = "macos")]

pub mod dialog;
mod image_layer;
pub mod permission;
mod present;
pub mod window_fx;

pub use image_layer::ImageLayer;

use std::sync::Arc;

use present::LayerTarget;

use screencapturekit::cv::CVPixelBufferLockFlags;
use screencapturekit::prelude::*;
use screencapturekit::screenshot_manager::{CGImageExt, SCScreenshotManager};
use screencapturekit::shareable_content::SCShareableContentInfo;
use screencapturekit::stream::configuration::SCCaptureResolutionType;

use mirilla_core::{
    CaptureError, CaptureRequest, CaptureSession, DisplayId, DisplayInfo, Frame, FrameOutput,
    FrameSink, FrameView, Rect, ScreenCapturer,
};

#[derive(Default)]
pub struct MacCapturer;

impl MacCapturer {
    pub fn new() -> Self {
        Self
    }
}

fn map_err(e: SCError) -> CaptureError {
    let msg = e.to_string();
    // Ask macOS rather than trust the wording of the error, which is not a stable API.
    // The wording stays as a fallback in case the answer is stale.
    if !permission::has_screen_capture_access() || mentions_permission(&msg) {
        CaptureError::PermissionDenied(msg)
    } else {
        CaptureError::Backend(msg)
    }
}

fn mentions_permission(msg: &str) -> bool {
    let lower = msg.to_lowercase();
    ["permission", "denied", "declined", "not authorized", "tcc"]
        .iter()
        .any(|k| lower.contains(k))
}

fn shareable_content() -> Result<SCShareableContent, CaptureError> {
    SCShareableContent::get().map_err(map_err)
}

fn find_display(content: &SCShareableContent, id: DisplayId) -> Result<SCDisplay, CaptureError> {
    content
        .displays()
        .into_iter()
        .find(|d| d.display_id() == id)
        .ok_or(CaptureError::DisplayNotFound(id))
}

/// Filter for `display` that hides every window belonging to this process, except the
/// windows whose ids are in `keep`.
fn filter_excluding_self(
    content: &SCShareableContent,
    display: &SCDisplay,
    keep: &[u64],
) -> Result<SCContentFilter, CaptureError> {
    let pid = std::process::id() as i32;
    let builder = SCContentFilter::create().with_display(display);
    let windows = content.windows();
    let kept: Vec<&SCWindow> = windows
        .iter()
        .filter(|w| keep.contains(&(w.window_id() as u64)))
        .collect();

    if let Some(app) = content
        .applications()
        .into_iter()
        .find(|a| a.process_id() == pid)
    {
        // Excluding the whole app also covers windows created after the filter.
        return builder
            .with_excluding_applications(&[&app], &kept)
            .build()
            .map_err(map_err);
    }
    // Not listed yet (no windows at query time): exclude whatever windows we have.
    let refs: Vec<&SCWindow> = windows
        .iter()
        .filter(|w| {
            w.owning_application()
                .is_some_and(|a| a.process_id() == pid)
                && !keep.contains(&(w.window_id() as u64))
        })
        .collect();
    builder
        .with_excluding_windows(&refs)
        .build()
        .map_err(map_err)
}

fn display_info(display: &SCDisplay) -> DisplayInfo {
    let f = display.frame();
    let scale = SCContentFilter::create()
        .with_display(display)
        .with_excluding_windows(&[])
        .build()
        .ok()
        .and_then(|filter| SCShareableContentInfo::for_filter(&filter))
        .map(|info| info.point_pixel_scale() as f64)
        .filter(|s| *s > 0.0)
        .unwrap_or(1.0);
    DisplayInfo {
        id: display.display_id(),
        bounds: Rect::new(f.origin.x, f.origin.y, f.size.width, f.size.height),
        scale,
        // The main display is the one whose origin is the global (0,0).
        is_primary: f.origin.x == 0.0 && f.origin.y == 0.0,
    }
}

fn stream_config(request: &CaptureRequest, scale: f64) -> SCStreamConfiguration {
    let px = request.region.to_pixels(scale);
    let r = request.region;
    let mut config = SCStreamConfiguration::new()
        .with_source_rect(CGRect::new(r.x, r.y, r.width, r.height))
        // Output at native pixel density: crisp on Retina.
        .with_width(px.width.max(2))
        .with_height(px.height.max(2))
        .with_pixel_format(PixelFormat::BGRA)
        .with_shows_cursor(request.show_cursor)
        .with_fps(request.fps.max(1))
        // One surface may be on screen while others are being filled.
        .with_queue_depth(5);
    // Never let macOS pick a lower resolution. Best effort: older systems keep the default.
    let _ = config.set_capture_resolution_type(SCCaptureResolutionType::Best);
    // sRGB is what call apps expect; avoids washed-out or shifted colours from P3 displays.
    let _ = config.set_color_space_name("kCGColorSpaceSRGB");
    config
}

impl ScreenCapturer for MacCapturer {
    fn displays(&self) -> Result<Vec<DisplayInfo>, CaptureError> {
        Ok(shareable_content()?
            .displays()
            .iter()
            .map(display_info)
            .collect())
    }

    fn screenshot(&self, id: DisplayId) -> Result<Frame, CaptureError> {
        let content = shareable_content()?;
        let display = find_display(&content, id)?;
        let info = display_info(&display);
        let (w, h) = info.pixel_size();
        let filter = filter_excluding_self(&content, &display, &[])?;
        let config = SCStreamConfiguration::new()
            .with_width(w)
            .with_height(h)
            .with_pixel_format(PixelFormat::BGRA)
            .with_shows_cursor(false);
        let image = SCScreenshotManager::capture_image(&filter, &config).map_err(map_err)?;
        let data = image.bgra_data().map_err(map_err)?;
        let (iw, ih) = (image.width() as u32, image.height() as u32);
        if data.len() != iw as usize * ih as usize * 4 {
            return Err(CaptureError::Backend(
                "unexpected screenshot buffer size".into(),
            ));
        }
        Ok(Frame::new(iw, ih, data))
    }

    fn supports_window_output(&self) -> bool {
        true
    }

    fn start(
        &self,
        request: CaptureRequest,
        output: FrameOutput,
    ) -> Result<Box<dyn CaptureSession>, CaptureError> {
        let content = shareable_content()?;
        let display = find_display(&content, request.display)?;
        let scale = display_info(&display).scale;
        let filter = filter_excluding_self(&content, &display, &[])?;
        let config = stream_config(&request, scale);

        let handler = match output {
            FrameOutput::Pixels(sink) => FrameHandler::Pixels(sink),
            FrameOutput::Window(handle) => {
                FrameHandler::Layer(Arc::new(LayerTarget::attach(handle)?))
            }
        };
        let mut stream = SCStream::new(&filter, &config).map_err(map_err)?;
        stream
            .add_output_handler(handler, SCStreamOutputType::Screen)
            .map_err(map_err)?;
        stream.start_capture().map_err(map_err)?;

        Ok(Box::new(MacSession {
            stream,
            request,
            scale,
            running: true,
        }))
    }
}

/// Receives frames on ScreenCaptureKit's queue.
enum FrameHandler {
    /// Lock the buffer and hand the pixels to the app (portable path, one copy).
    Pixels(Arc<dyn FrameSink>),
    /// Hand the IOSurface to the window's layer (zero-copy path).
    Layer(Arc<LayerTarget>),
}

impl SCStreamOutputTrait for FrameHandler {
    fn did_output_sample_buffer(&self, sample: CMSampleBuffer, kind: SCStreamOutputType) {
        if !matches!(kind, SCStreamOutputType::Screen) {
            return;
        }
        // Idle/blank status frames carry no image.
        let Some(buffer) = sample.pixel_buffer() else {
            return;
        };
        let sink = match self {
            FrameHandler::Layer(target) => return target.show(&buffer),
            FrameHandler::Pixels(sink) => sink,
        };
        let Ok(guard) = buffer.lock(CVPixelBufferLockFlags::READ_ONLY) else {
            return;
        };
        // SAFETY: the slice is only used while `guard` keeps the buffer locked.
        let Some(data) = (unsafe { guard.as_slice() }) else {
            return;
        };
        sink.push(FrameView {
            width: guard.width() as u32,
            height: guard.height() as u32,
            stride: guard.bytes_per_row(),
            data,
        });
    }
}

struct MacSession {
    stream: SCStream,
    request: CaptureRequest,
    scale: f64,
    running: bool,
}

impl CaptureSession for MacSession {
    fn set_region(&mut self, region: Rect) -> Result<(), CaptureError> {
        self.request.region = region;
        self.stream
            .update_configuration(&stream_config(&self.request, self.scale))
            .map_err(map_err)
    }

    fn set_visible_windows(&mut self, ids: &[u64]) -> Result<(), CaptureError> {
        let content = shareable_content()?;
        let display = find_display(&content, self.request.display)?;
        let filter = filter_excluding_self(&content, &display, ids)?;
        self.stream.update_content_filter(&filter).map_err(map_err)
    }

    fn stop(&mut self) {
        if std::mem::take(&mut self.running) {
            let _ = self.stream.stop_capture();
        }
    }
}

impl Drop for MacSession {
    fn drop(&mut self) {
        self.stop();
    }
}
