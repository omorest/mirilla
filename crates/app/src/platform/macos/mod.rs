//! Everything that talks to macOS: screen capture, native dialogs, the screen recording
//! permission and the window tweaks winit can't express. The only place in the app where
//! `unsafe` is allowed.

#![allow(unsafe_code)]

mod capture;
mod dialog;
mod image_layer;
mod permission;
mod preferences;
mod present;
mod window_fx;

use capture::MacCapturer;
use image_layer::ImageLayer;
use std::sync::Arc;

use mirilla_core::ScreenCapturer;
use winit::platform::macos::{WindowAttributesExtMacOS, WindowExtMacOS};
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{Window, WindowAttributes};

pub fn capturer() -> Arc<dyn ScreenCapturer> {
    Arc::new(MacCapturer::new())
}

pub fn overlay_attributes(attrs: WindowAttributes) -> WindowAttributes {
    attrs.with_has_shadow(false)
}

/// "Simple" fullscreen covers the menu bar and Dock without creating a new Space
/// (no slide animation, the frozen screenshot lines up with the real screen).
pub fn prepare_overlay(window: &Window) {
    window.set_simple_fullscreen(true);
}

pub fn indicator_attributes(attrs: WindowAttributes) -> WindowAttributes {
    attrs.with_has_shadow(false)
}

/// Whole-window opacity (translucent region editor).
pub fn set_window_alpha(window: &Window, alpha: f64) {
    if let Ok(h) = window.window_handle() {
        window_fx::set_window_alpha(h.as_raw(), alpha);
    }
}

/// Rounded corners for a window created with `with_transparent(true)`.
pub fn round_corners(window: &Window, radius: f64) {
    if let Ok(h) = window.window_handle() {
        window_fx::set_corner_radius(h.as_raw(), radius);
    }
}

/// Usable part of the display (no menu bar / Dock), global logical points.
pub fn work_area(display_bounds: mirilla_core::Rect) -> mirilla_core::Rect {
    window_fx::work_area(display_bounds).unwrap_or(display_bounds)
}

/// Platform window id, used to include a window of ours in the capture.
pub fn window_id(window: &Window) -> Option<u64> {
    let h = window.window_handle().ok()?;
    window_fx::window_number(h.as_raw())
}

/// Shows a premultiplied RGBA image with transparency in a transparent window.
pub struct AlphaSurface(ImageLayer);

impl AlphaSurface {
    pub fn new(window: &Window) -> Option<Self> {
        let h = window.window_handle().ok()?;
        ImageLayer::attach(h.as_raw()).map(Self)
    }

    pub fn show(&self, width: u32, height: u32, rgba: &[u8]) {
        self.0.show(width, height, rgba);
    }
}

/// Keep a window above the app's other "always on top" windows (the floating menu must
/// never be covered by the drawing layer or the move/resize veil).
pub fn raise_above_floating(window: &Window) {
    if let Ok(h) = window.window_handle() {
        window_fx::raise_above_floating(h.as_raw());
    }
}

pub const PERMISSION_HINT: &str = "Turn on Mirilla in\n  System Settings → Privacy & Security → Screen & System Audio Recording\n(if you started it from a terminal or editor, turn on that app instead), then open it again.\nIf it is already turned on, remove it from the list with the − button and add it again.";

const SCREEN_RECORDING_SETTINGS: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

/// Call when capture failed for lack of permission. Asks the OS for it, which also lists
/// Mirilla in System Settings, and returns `true` if the OS is showing its own prompt (the
/// first time only), so the app shouldn't put a second dialog next to it.
pub fn os_prompts_for_permission() -> bool {
    let first_time = permission::mark_permission_requested();
    permission::request_screen_capture_access();
    first_time
}

/// Blocking native error dialog, for when there is no terminal to read the error from.
/// With `permission`, it offers to open the screen recording settings.
pub fn show_error(title: &str, message: &str, permission: bool) {
    let buttons: &[&str] = if permission {
        &["Open System Settings", "Quit"]
    } else {
        &["Quit"]
    };
    let clicked = dialog::alert(title, message, buttons);
    if permission && clicked == 0 {
        let _ = std::process::Command::new("open")
            .arg(SCREEN_RECORDING_SETTINGS)
            .status();
    }
}

/// Native warning that doesn't block: the app keeps running while it is on screen.
pub fn show_warning(title: &str, message: &str) {
    dialog::notice(title, message);
}

/// The region shared the last time Mirilla ran, to start the selection from it.
pub fn last_region() -> Option<mirilla_core::Rect> {
    preferences::last_region()
}

pub fn remember_region(region: mirilla_core::Rect) {
    preferences::set_last_region(region);
}
