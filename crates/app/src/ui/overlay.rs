//! Full-screen selection overlay: a frozen, dimmed screenshot with an editable rectangle
//! (move, resize, redraw, confirm with ✓ or Enter). All selection logic lives in
//! `mirilla_core::selection`; this is only the view.

use std::error::Error;

use mirilla_core::render::{Image, OverlayScene, compose_overlay};
use mirilla_core::selection::{Handle, Hit, Selection, SelectionInput, SelectionOutcome};
use mirilla_core::{DisplayInfo, Frame, Point, Rect, ShareConfig};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Window, WindowId, WindowLevel};

use super::pixel_window::PixelWindow;
use crate::platform;

pub enum OverlayAction {
    None,
    /// Region in display-local logical points.
    Confirmed(Rect),
    Cancelled,
}

pub struct Overlay {
    win: PixelWindow,
    display: DisplayInfo,
    bright: Image,
    dimmed: Image,
    selection: Selection,
    cursor: Point,
    accent: u32,
    surface: u32,
    tint: f32,
    radius: f64,
}

impl Overlay {
    pub fn new(
        event_loop: &ActiveEventLoop,
        display: DisplayInfo,
        screenshot: &Frame,
        initial: Option<Rect>,
        config: &ShareConfig,
    ) -> Result<Self, Box<dyn Error>> {
        let b = display.bounds;
        let attrs = Window::default_attributes()
            .with_title("Select region")
            .with_decorations(false)
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_position(LogicalPosition::new(b.x, b.y))
            .with_inner_size(LogicalSize::new(b.width, b.height));
        let win = PixelWindow::new(event_loop, platform::overlay_attributes(attrs))?;
        platform::prepare_overlay(&win.window);
        win.window.focus_window();
        win.window.request_redraw();

        let bright = Image::from_frame(screenshot);
        let dimmed = bright.dimmed(config.overlay_dim);
        Ok(Self {
            selection: Selection::new(display.local_bounds(), config.min_selection, initial),
            win,
            display,
            bright,
            dimmed,
            cursor: Point::default(),
            accent: config.accent,
            surface: config.surface,
            tint: config.selection_tint,
            radius: config.corner_radius,
        })
    }

    pub fn id(&self) -> WindowId {
        self.win.id()
    }

    pub fn display(&self) -> &DisplayInfo {
        &self.display
    }

    pub fn handle(&mut self, event: &WindowEvent) -> OverlayAction {
        let input = match event {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f64>(self.win.scale());
                self.cursor = Point::new(p.x, p.y);
                Some(SelectionInput::Move(self.cursor))
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => Some(match state {
                ElementState::Pressed => SelectionInput::Press(self.cursor),
                ElementState::Released => SelectionInput::Release(self.cursor),
            }),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key: Key::Named(key),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => match key {
                NamedKey::Escape => Some(SelectionInput::Cancel),
                NamedKey::Enter => Some(SelectionInput::Confirm),
                _ => None,
            },
            WindowEvent::RedrawRequested => {
                self.redraw();
                None
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.win.window.request_redraw();
                None
            }
            _ => None,
        };
        let Some(input) = input else {
            return OverlayAction::None;
        };

        let was_dragging = self.selection.is_dragging();
        let outcome = self.selection.handle(input);
        self.win
            .window
            .set_cursor(cursor_for(self.selection.hit_test(self.cursor)));
        match outcome {
            SelectionOutcome::Confirmed(rect) => OverlayAction::Confirmed(rect),
            SelectionOutcome::Cancelled => OverlayAction::Cancelled,
            SelectionOutcome::Pending => {
                if was_dragging || self.selection.is_dragging() {
                    self.win.window.request_redraw();
                }
                OverlayAction::None
            }
        }
    }

    fn redraw(&mut self) {
        let scale = self.win.scale();
        let sel = &self.selection;
        let controls = sel.show_controls();
        let scene = OverlayScene {
            selection: sel.rect().to_pixels(scale),
            handles: if controls {
                sel.handle_rects()
                    .iter()
                    .map(|r| r.to_pixels(scale))
                    .collect()
            } else {
                Vec::new()
            },
            button: controls.then(|| sel.confirm_button().to_pixels(scale)),
            cancel_button: controls.then(|| sel.cancel_button().to_pixels(scale)),
            accent: self.accent,
            secondary: self.surface,
            tint: self.tint,
            scale,
            radius: self.radius,
        };
        let (bright, dimmed) = (&mut self.bright, &mut self.dimmed);
        self.win.draw(|buf, w, h| {
            // The window may not match the screenshot exactly (e.g. while entering fullscreen).
            if bright.width != w || bright.height != h {
                *bright = bright.resized(w, h);
                *dimmed = dimmed.resized(w, h);
            }
            compose_overlay(bright, dimmed, &scene, buf);
        });
    }
}

fn cursor_for(hit: Hit) -> CursorIcon {
    match hit {
        Hit::Outside => CursorIcon::Crosshair,
        Hit::Inside => CursorIcon::Move,
        Hit::ConfirmButton | Hit::CancelButton => CursorIcon::Pointer,
        Hit::Handle(Handle::N | Handle::S) => CursorIcon::NsResize,
        Hit::Handle(Handle::E | Handle::W) => CursorIcon::EwResize,
        Hit::Handle(Handle::NE | Handle::SW) => CursorIcon::NeswResize,
        Hit::Handle(Handle::NW | Handle::SE) => CursorIcon::NwseResize,
    }
}
