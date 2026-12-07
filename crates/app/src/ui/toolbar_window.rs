//! The floating menu window. Its state and layout are a `mirilla_core::toolbar::Toolbar`
//! owned by the share session; this only draws it and reports clicks.

use std::error::Error;

use mirilla_core::render::{ToolbarStyle, render_toolbar, rgb};
use mirilla_core::toolbar::{Toolbar, ToolbarItem};
use mirilla_core::{Point, ShareConfig, Size};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Window, WindowId, WindowLevel};

use super::pixel_window::PixelWindow;
use crate::platform;

const CORNER_RADIUS: f64 = 10.0;

pub enum ToolbarEvent {
    Click(ToolbarItem),
    /// Esc while a tool is active.
    Escape,
}

pub struct ToolbarWindow {
    win: PixelWindow,
    cursor: Point,
    style: ToolbarStyle,
}

impl ToolbarWindow {
    /// `position`: global logical top-left.
    pub fn new(
        event_loop: &ActiveEventLoop,
        position: Point,
        size: Size,
        config: &ShareConfig,
    ) -> Result<Self, Box<dyn Error>> {
        let attrs = Window::default_attributes()
            .with_title("Mirilla menu")
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(true)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_position(LogicalPosition::new(position.x, position.y))
            .with_inner_size(LogicalSize::new(size.width, size.height));
        let win = PixelWindow::new(event_loop, platform::indicator_attributes(attrs))?;
        platform::round_corners(&win.window, CORNER_RADIUS);
        // Always clickable, even while a tool window (drawing / move / resize) is in front.
        platform::raise_above_floating(&win.window);
        win.window.request_redraw();
        Ok(Self {
            win,
            cursor: Point::default(),
            style: ToolbarStyle {
                background: config.surface,
                accent: config.accent,
                danger: rgb(0xF4, 0x3F, 0x5E),
                icon: rgb(0xFF, 0xFF, 0xFF),
            },
        })
    }

    pub fn id(&self) -> WindowId {
        self.win.id()
    }

    /// Move, resize and redraw. `position`: global logical top-left.
    pub fn place(&self, position: Point, size: Size) {
        let _ = self
            .win
            .window
            .request_inner_size(LogicalSize::new(size.width, size.height));
        self.win
            .window
            .set_outer_position(LogicalPosition::new(position.x, position.y));
        self.win.window.request_redraw();
    }

    pub fn handle(&mut self, event: &WindowEvent, toolbar: &Toolbar) -> Option<ToolbarEvent> {
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f64>(self.win.scale());
                self.cursor = Point::new(p.x, p.y);
                let icon = if toolbar.hit(self.cursor).is_some() {
                    CursorIcon::Pointer
                } else {
                    CursorIcon::Default
                };
                self.win.window.set_cursor(icon);
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => return toolbar.hit(self.cursor).map(ToolbarEvent::Click),
            // Clicking the menu gives it keyboard focus; Esc still leaves the active tool.
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key: Key::Named(NamedKey::Escape),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } if toolbar.tool().is_some() => return Some(ToolbarEvent::Escape),
            WindowEvent::RedrawRequested => {
                let (style, scale) = (self.style, self.win.scale());
                self.win
                    .draw(|buf, w, h| render_toolbar(buf, w, h, toolbar, &style, scale));
            }
            WindowEvent::Resized(_) => self.win.window.request_redraw(),
            _ => {}
        }
        None
    }
}
