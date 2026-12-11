//! The only place where the app knows which OS it runs on.
//!
//! Each platform module exposes the same functions:
//! - `capturer()`: the `ScreenCapturer` backend for this OS.
//! - `overlay_attributes` / `prepare_overlay`: make the selection overlay cover the screen.
//! - `indicator_attributes`: tweaks for the border windows.
//! - `set_window_alpha` / `round_corners`: translucent editor, rounded floating menu.
//! - `work_area`: the usable part of a display (no menu bar / Dock / taskbar).
//! - `window_id` / `AlphaSurface`: the see-through drawing overlay (included in capture).
//! - `raise_above_floating`: keep the floating menu above the tool windows.
//! - `PERMISSION_HINT`: how to grant screen-capture permission.
//! - `os_prompts_for_permission`: ask the OS for the permission; is its own prompt showing?
//! - `show_error`: native error dialog (the app may have no terminal).
//! - `show_warning`: native warning that doesn't block, for problems while sharing.
//! - `last_region` / `remember_region`: the region shared last time, kept between runs.
//!
//! Adding an OS = add a folder with these functions and an implementation of
//! `ScreenCapturer`. Nothing else changes.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::*;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod unsupported;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub use unsupported::*;
