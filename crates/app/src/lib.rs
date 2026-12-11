//! Mirilla's app: the windows (winit + softbuffer) and the code for each operating system.
//!
//! - `mirilla-core` decides: selection, menu, drawing, the app's flow. No OS, no windows.
//! - [`ui`] shows the windows and [`app`] wires them to the flow.
//! - [`platform`] is the only place that knows which OS this is; all macOS code is in
//!   `platform/macos/` and all Windows code in `platform/windows/`.

#![deny(unsafe_code)]

pub mod app;
pub mod platform;
pub mod ui;
