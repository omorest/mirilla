//! Small AppKit window tweaks the cross-platform UI can't express through winit.

use mirilla_core::RawWindowHandle;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_quartz_core::CALayer;

fn ns_view(handle: RawWindowHandle) -> Option<*mut AnyObject> {
    match handle {
        RawWindowHandle::AppKit(h) => Some(h.ns_view.as_ptr().cast()),
        _ => None,
    }
}

/// Opacity of the whole window (0..1). Used for the translucent region editor.
/// Must be called on the main thread.
pub fn set_window_alpha(handle: RawWindowHandle, alpha: f64) {
    let Some(view) = ns_view(handle) else { return };
    // SAFETY: live NSView from winit, main thread.
    unsafe {
        let window: *mut AnyObject = msg_send![view, window];
        if !window.is_null() {
            let _: () = msg_send![window, setAlphaValue: alpha];
        }
    }
}

/// Round the window's corners by clipping its content layer. The window must have been
/// created transparent (non-opaque) so the clipped corners show what's behind.
/// Must be called on the main thread.
pub fn set_corner_radius(handle: RawWindowHandle, radius: f64) {
    let Some(view) = ns_view(handle) else { return };
    // SAFETY: live NSView from winit, main thread.
    unsafe {
        let _: () = msg_send![view, setWantsLayer: true];
        let layer: Option<Retained<CALayer>> = msg_send![view, layer];
        if let Some(layer) = layer {
            layer.setCornerRadius(radius);
            layer.setMasksToBounds(true);
        }
    }
}

/// Usable area (global top-left logical points) of the screen whose frame is `bounds`:
/// excludes the menu bar and the Dock. `None` if no screen matches.
/// Must be called on the main thread.
pub fn work_area(bounds: mirilla_core::Rect) -> Option<mirilla_core::Rect> {
    use objc2::class;
    use objc2_core_foundation::CGRect;

    // SAFETY: plain NSScreen getters, main thread.
    unsafe {
        let screens: *mut AnyObject = msg_send![class!(NSScreen), screens];
        if screens.is_null() {
            return None;
        }
        let count: usize = msg_send![screens, count];
        // AppKit uses bottom-left coordinates relative to the primary screen (index 0).
        let mut primary_height = None;
        for i in 0..count {
            let screen: *mut AnyObject = msg_send![screens, objectAtIndex: i];
            let frame: CGRect = msg_send![screen, frame];
            let visible: CGRect = msg_send![screen, visibleFrame];
            let ph = *primary_height.get_or_insert(frame.size.height);
            let top = ph - (frame.origin.y + frame.size.height);
            let matches = (frame.origin.x - bounds.x).abs() < 1.0
                && (top - bounds.y).abs() < 1.0
                && (frame.size.width - bounds.width).abs() < 1.0;
            if matches {
                return Some(mirilla_core::Rect::new(
                    visible.origin.x,
                    ph - (visible.origin.y + visible.size.height),
                    visible.size.width,
                    visible.size.height,
                ));
            }
        }
        None
    }
}

/// The window server id (`NSWindow.windowNumber`) of the window owning `handle`.
/// Used to include specific windows of ours in the capture.
pub fn window_number(handle: RawWindowHandle) -> Option<u64> {
    let view = ns_view(handle)?;
    // SAFETY: live NSView from winit, main thread.
    unsafe {
        let window: *mut AnyObject = msg_send![view, window];
        if window.is_null() {
            return None;
        }
        let n: isize = msg_send![window, windowNumber];
        (n > 0).then_some(n as u64)
    }
}

/// `NSStatusWindowLevel`: above floating windows (`NSFloatingWindowLevel`, which winit uses
/// for "always on top"), so the floating menu can never be covered by the drawing layer or
/// the move/resize veil.
const STATUS_WINDOW_LEVEL: isize = 25;

/// Put the window above every "always on top" window of the app. Main thread only.
pub fn raise_above_floating(handle: RawWindowHandle) {
    let Some(view) = ns_view(handle) else { return };
    // SAFETY: live NSView from winit, main thread.
    unsafe {
        let window: *mut AnyObject = msg_send![view, window];
        if !window.is_null() {
            let _: () = msg_send![window, setLevel: STATUS_WINDOW_LEVEL];
        }
    }
}
