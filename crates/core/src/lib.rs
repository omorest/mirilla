//! # mirilla-core
//!
//! Everything that is the same on macOS, Windows and Linux:
//!
//! - [`geometry`]: points/rects, logical↔pixel conversion, window placement.
//! - [`selection`]: the editable region (move/resize/draw/confirm, plus Move/Resize tools).
//! - [`toolbar`]: the floating menu shown while sharing.
//! - [`session`]: what happens while sharing (active tool, region, when the capture follows).
//! - [`flow`]: the app's phases (loading, selecting, sharing) and how it reports an error on exit.
//! - [`annotate`]: freehand drawings over the region (strokes, undo, rasterising).
//! - [`frame`]: BGRA frames and the capture→UI mailbox ([`frame::LatestFrame`]).
//! - [`render`]: software rendering (letterboxing, overlay composition).
//! - [`vector`]: anti-aliased shapes and icons (tiny-skia).
//! - [`capture`]: the [`capture::ScreenCapturer`] trait each OS backend implements.
//! - [`config`]: user-tunable settings.
//!
//! This crate has **no OS or UI dependencies** (only `raw-window-handle`, a plain enum of
//! native window handles): a new platform only needs to implement
//! `ScreenCapturer` in its own `mirilla-platform-*` crate.

pub mod annotate;
pub mod capture;
pub mod config;
pub mod flow;
pub mod frame;
pub mod geometry;
pub mod render;
pub mod selection;
pub mod session;
pub mod toolbar;
pub mod vector;

pub use capture::{
    CaptureError, CaptureRequest, CaptureSession, DisplayId, DisplayInfo, FrameOutput,
    RawWindowHandle, ScreenCapturer,
};
pub use config::ShareConfig;
pub use frame::{Frame, FrameSink, FrameView, LatestFrame};
pub use geometry::{PixelRect, Point, Rect, Size};
