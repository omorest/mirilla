//! Zero-copy presentation: show ScreenCaptureKit's IOSurfaces directly in a window.
//!
//! Each captured frame already lives in GPU-shareable memory (an IOSurface). Setting it as a
//! `CALayer`'s `contents` makes the window server composite it as-is: no CPU copies, no
//! pixel conversion, no upload. This is what Apple's own ScreenCaptureKit sample does.

use mirilla_core::{CaptureError, RawWindowHandle};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_quartz_core::{
    CAAutoresizingMask, CALayer, CATransaction, kCAFilterTrilinear, kCAGravityResizeAspect,
};
use screencapturekit::cv::CVPixelBuffer;

/// A layer added on top of a window's content view that displays frames.
pub(crate) struct LayerTarget {
    layer: Retained<CALayer>,
}

// SAFETY: CALayer properties may be set from any thread inside an explicit CATransaction
// (Core Animation is thread-safe for that); `show` always does so. Creation and removal
// happen on the main thread (see `attach` and `Drop`).
unsafe impl Send for LayerTarget {}
unsafe impl Sync for LayerTarget {}

impl LayerTarget {
    /// Install the frame layer in `handle`'s view. Must be called on the main thread.
    pub(crate) fn attach(handle: RawWindowHandle) -> Result<Self, CaptureError> {
        let RawWindowHandle::AppKit(h) = handle else {
            return Err(CaptureError::Backend(
                "expected an AppKit window handle".into(),
            ));
        };
        let view = h.ns_view.as_ptr().cast::<AnyObject>();
        // SAFETY: `ns_view` is a live NSView owned by the caller's window, and we are on the
        // main thread as required by AppKit.
        unsafe {
            let _: () = msg_send![view, setWantsLayer: true];
            let root: Option<Retained<CALayer>> = msg_send![view, layer];
            let root = root.ok_or(CaptureError::Backend("view has no layer".into()))?;

            // Letterbox colour when the window's aspect differs from the region's.
            let window: *mut AnyObject = msg_send![view, window];
            if !window.is_null() {
                let black: *mut AnyObject = msg_send![class!(NSColor), blackColor];
                let _: () = msg_send![window, setBackgroundColor: black];
            }

            let layer = CALayer::new();
            layer.setContentsGravity(kCAGravityResizeAspect);
            // Match the window's Retina scale and use a high-quality filter if the window is
            // ever smaller than the frame, so text stays sharp.
            if !window.is_null() {
                let scale: f64 = msg_send![window, backingScaleFactor];
                layer.setContentsScale(scale);
            }
            layer.setMinificationFilter(kCAFilterTrilinear);
            layer.setOpaque(true);
            layer.setFrame(root.bounds());
            layer.setAutoresizingMask(
                CAAutoresizingMask::LayerWidthSizable | CAAutoresizingMask::LayerHeightSizable,
            );
            root.addSublayer(&layer);
            Ok(Self { layer })
        }
    }

    /// Display a captured frame. Called on ScreenCaptureKit's queue.
    pub(crate) fn show(&self, buffer: &CVPixelBuffer) {
        let Some(surface) = buffer.io_surface() else {
            return;
        };
        CATransaction::begin();
        CATransaction::setDisableActions(true); // no implicit cross-fade between frames
        // SAFETY: an IOSurfaceRef is toll-free bridged to the `IOSurface` Objective-C class,
        // which CALayer accepts as `contents`. The layer retains it.
        unsafe {
            let obj = &*surface.as_ptr().cast::<AnyObject>();
            self.layer.setContents(Some(obj));
        }
        CATransaction::commit();
    }
}

impl Drop for LayerTarget {
    fn drop(&mut self) {
        CATransaction::begin();
        // SAFETY: clearing contents is always valid.
        unsafe { self.layer.setContents(None) };
        self.layer.removeFromSuperlayer();
        CATransaction::commit();
    }
}
