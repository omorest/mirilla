//! Everything that talks to Windows: screen capture, native dialogs and the window tweaks
//! winit can't express. Together with `platform/macos/`, the only place where `unsafe` is
//! allowed.
//!
//! Requires Windows 10 version 2004 or later (for `WDA_EXCLUDEFROMCAPTURE`).

#![allow(unsafe_code)]

mod alpha_surface;
mod capture;
mod dialog;
mod preferences;
mod window_fx;

use std::sync::Arc;

use mirilla_core::{RawWindowHandle, ScreenCapturer};
use windows::Win32::Foundation::HWND;
use winit::platform::windows::WindowAttributesExtWindows;
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{Fullscreen, Window, WindowAttributes};

use capture::WinCapturer;

pub fn capturer() -> Arc<dyn ScreenCapturer> {
    // Called on the UI thread before the event loop runs, which is where the hooks must live.
    window_fx::watch_windows();
    Arc::new(WinCapturer::new())
}

fn hwnd(window: &Window) -> Option<HWND> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut _)),
        _ => None,
    }
}

/// Windows created through these attributes are left out of the capture.
fn hidden(attrs: WindowAttributes) -> WindowAttributes {
    attrs
        .with_skip_taskbar(true)
        .with_class_name(window_fx::HIDDEN_CLASS)
}

pub fn overlay_attributes(attrs: WindowAttributes) -> WindowAttributes {
    hidden(attrs)
}

/// Borderless fullscreen covers the taskbar without changing the display mode.
pub fn prepare_overlay(window: &Window) {
    if let Some(h) = hwnd(window) {
        window_fx::hide_if_marked(h);
    }
    window.set_fullscreen(Some(Fullscreen::Borderless(window.current_monitor())));
}

/// softbuffer can't draw alpha on Windows, so these windows are opaque; the ones that need
/// transparency get it from [`AlphaSurface`] or [`set_window_alpha`].
pub fn indicator_attributes(attrs: WindowAttributes) -> WindowAttributes {
    hidden(attrs).with_transparent(false)
}

pub fn set_window_alpha(window: &Window, alpha: f64) {
    if let Some(h) = hwnd(window) {
        window_fx::hide_if_marked(h);
        window_fx::set_alpha(h, alpha);
    }
}

/// Windows 11 rounds the corners with its own radius; Windows 10 keeps them square.
pub fn round_corners(window: &Window, _radius: f64) {
    if let Some(h) = hwnd(window) {
        window_fx::hide_if_marked(h);
        window_fx::round_corners(h);
    }
}

pub fn work_area(display_bounds: mirilla_core::Rect) -> mirilla_core::Rect {
    capture::work_area(display_bounds).unwrap_or(display_bounds)
}

pub fn window_id(window: &Window) -> Option<u64> {
    hwnd(window).map(|h| h.0 as u64)
}

/// Shows a premultiplied RGBA image with transparency, as a layered window.
pub struct AlphaSurface(alpha_surface::LayeredSurface);

impl AlphaSurface {
    pub fn new(window: &Window) -> Option<Self> {
        let h = hwnd(window)?;
        window_fx::hide_if_marked(h);
        alpha_surface::LayeredSurface::attach(h).map(Self)
    }

    pub fn show(&self, width: u32, height: u32, rgba: &[u8]) {
        self.0.show(width, height, rgba);
    }
}

pub fn raise_above_floating(window: &Window) {
    if let Some(h) = hwnd(window) {
        window_fx::hide_if_marked(h);
        window_fx::keep_on_top(h);
    }
}

/// Windows doesn't ask for a screen recording permission.
pub const PERMISSION_HINT: &str = "";

pub fn os_prompts_for_permission() -> bool {
    false
}

pub fn show_error(title: &str, message: &str, _permission: bool) {
    dialog::error(title, message);
}

pub fn show_warning(title: &str, message: &str) {
    dialog::warning(title, message);
}

pub fn last_region() -> Option<mirilla_core::Rect> {
    preferences::last_region()
}

pub fn remember_region(region: mirilla_core::Rect) {
    preferences::set_last_region(region);
}
