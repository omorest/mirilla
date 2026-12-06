//! See-through window over the shared region that shows annotations.
//!
//! It exists for the whole share (transparent and click-through) and is the one window of
//! ours that the capture **includes**, so the call sees what you draw. With the Draw tool
//! active it takes the mouse: drag to draw, ⌘Z / Ctrl+Z to undo, Esc to leave the tool.
//! Stroke logic and rasterising live in `mirilla_core::annotate`.

use std::error::Error;
use std::time::{Duration, Instant};

use mirilla_core::annotate::{Annotations, Persistence};
use mirilla_core::{DisplayInfo, Point, Rect, ShareConfig};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{CursorIcon, Window, WindowId, WindowLevel};

use crate::platform::{self, AlphaSurface};

pub enum DrawEvent {
    None,
    /// Esc: leave the Draw tool.
    Exit,
}

pub struct DrawWindow {
    window: Window,
    surface: Option<AlphaSurface>,
    annotations: Annotations,
    display_origin: Point,
    region: Rect,
    active: bool,
    cursor: Point,
    modifiers: ModifiersState,
    fade_after: Duration,
}

impl DrawWindow {
    pub fn new(
        event_loop: &ActiveEventLoop,
        display: &DisplayInfo,
        region: Rect,
        config: &ShareConfig,
    ) -> Result<Self, Box<dyn Error>> {
        let origin = display.bounds.origin();
        let attrs = Window::default_attributes()
            .with_title("Mirilla drawing")
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(true)
            .with_active(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_position(LogicalPosition::new(
                origin.x + region.x,
                origin.y + region.y,
            ))
            .with_inner_size(LogicalSize::new(region.width, region.height));
        let window = event_loop.create_window(platform::indicator_attributes(attrs))?;
        let _ = window.set_cursor_hittest(false);
        let surface = AlphaSurface::new(&window);
        if surface.is_none() {
            eprintln!("drawing overlay is not supported on this platform yet");
        }
        let mut annotations = Annotations::new(config.pen);
        annotations.resize(region.size(), window.scale_factor());
        if config.draw_fade {
            annotations.set_persistence(
                Persistence::Fade {
                    after: config.draw_fade_after,
                },
                Instant::now(),
            );
        }
        Ok(Self {
            window,
            surface,
            annotations,
            display_origin: origin,
            region,
            active: false,
            cursor: Point::default(),
            modifiers: ModifiersState::empty(),
            fade_after: config.draw_fade_after,
        })
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    /// Platform id, to include this window in the capture.
    pub fn platform_id(&self) -> Option<u64> {
        platform::window_id(&self.window)
    }

    /// With the Draw tool on, the window takes mouse input; otherwise clicks pass through.
    pub fn set_active(&mut self, active: bool) {
        self.active = active;
        let _ = self.window.set_cursor_hittest(active);
        self.window.set_cursor(if active {
            CursorIcon::Crosshair
        } else {
            CursorIcon::Default
        });
        if active {
            self.window.focus_window();
        } else {
            self.annotations.end(Instant::now());
        }
    }

    /// Give keyboard focus back (Esc, ⌘Z) after clicking the floating menu.
    pub fn focus(&self) {
        if self.active {
            self.window.focus_window();
        }
    }

    pub fn place(&mut self, region: Rect) {
        self.region = region;
        let o = self.display_origin;
        self.window
            .set_outer_position(LogicalPosition::new(o.x + region.x, o.y + region.y));
        let _ = self
            .window
            .request_inner_size(LogicalSize::new(region.width, region.height));
        self.annotations
            .resize(region.size(), self.window.scale_factor());
        self.present();
    }

    /// Drawings fade out after a while (`true`) or stay until cleared (`false`).
    pub fn set_fade(&mut self, fade: bool) {
        let persistence = if fade {
            Persistence::Fade {
                after: self.fade_after,
            }
        } else {
            Persistence::Permanent
        };
        self.annotations
            .set_persistence(persistence, Instant::now());
        self.present();
    }

    /// Advance fading; call when [`Self::next_wakeup`] is reached.
    pub fn tick(&mut self, now: Instant) {
        if self.annotations.tick(now) {
            self.present();
        }
    }

    pub fn next_wakeup(&self, now: Instant) -> Option<Instant> {
        self.annotations.next_wakeup(now)
    }

    pub fn clear(&mut self) {
        self.annotations.clear();
        self.present();
    }

    fn present(&self) {
        if let (Some(surface), Some(img)) = (&self.surface, self.annotations.image()) {
            surface.show(img.width, img.height, img.data);
        }
    }

    pub fn handle(&mut self, event: &WindowEvent) -> DrawEvent {
        match event {
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f64>(self.window.scale_factor());
                self.cursor = Point::new(p.x, p.y);
                if self.annotations.is_drawing() && self.annotations.extend(self.cursor) {
                    self.present();
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } if self.active => match state {
                ElementState::Pressed => {
                    self.annotations.begin(self.cursor);
                    self.present();
                }
                ElementState::Released => self.annotations.end(Instant::now()),
            },
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => match logical_key {
                Key::Named(NamedKey::Escape) => return DrawEvent::Exit,
                Key::Character(c)
                    if c.eq_ignore_ascii_case("z")
                        && (self.modifiers.super_key() || self.modifiers.control_key())
                        && self.annotations.undo() =>
                {
                    self.present();
                }
                _ => {}
            },
            WindowEvent::ScaleFactorChanged { .. } => {
                let region = self.region;
                self.place(region);
            }
            _ => {}
        }
        DrawEvent::None
    }
}
