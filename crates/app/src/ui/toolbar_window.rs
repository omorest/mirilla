//! The floating menu window. State and layout live in `mirilla_core::toolbar`.

use std::error::Error;

use mirilla_core::render::{ToolbarStyle, render_toolbar, rgb};
use mirilla_core::toolbar::{Toolbar, ToolbarAction};
use mirilla_core::{Point, ShareConfig, Size};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Window, WindowId, WindowLevel};

use super::pixel_window::PixelWindow;
use crate::platform;

const CORNER_RADIUS: f64 = 10.0;

pub struct ToolbarWindow {
    win: PixelWindow,
    pub state: Toolbar,
    cursor: Point,
    style: ToolbarStyle,
}

impl ToolbarWindow {
    /// `position`: global logical top-left.
    pub fn new(
        event_loop: &ActiveEventLoop,
        position: Point,
        config: &ShareConfig,
    ) -> Result<Self, Box<dyn Error>> {
        let state = Toolbar::with_fade(config.draw_fade);
        let size = state.size();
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
            state,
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

    pub fn size(&self) -> Size {
        self.state.size()
    }

    /// Move/resize to match the current state. `position`: global logical top-left.
    pub fn place(&self, position: Point) {
        let size = self.state.size();
        let _ = self
            .win
            .window
            .request_inner_size(LogicalSize::new(size.width, size.height));
        self.win
            .window
            .set_outer_position(LogicalPosition::new(position.x, position.y));
        self.win.window.request_redraw();
    }

    pub fn redraw_later(&self) {
        self.win.window.request_redraw();
    }

    pub fn handle(&mut self, event: &WindowEvent) -> Option<ToolbarAction> {
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f64>(self.win.scale());
                self.cursor = Point::new(p.x, p.y);
                let icon = if self.state.hit(self.cursor).is_some() {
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
            } => {
                let item = self.state.hit(self.cursor)?;
                let action = self.state.click(item);
                self.win.window.request_redraw();
                return Some(action);
            }
            // Clicking the menu gives it keyboard focus; Esc still leaves the active tool.
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key: Key::Named(NamedKey::Escape),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } if self.state.tool().is_some() => {
                self.state.clear_tool();
                self.win.window.request_redraw();
                return Some(ToolbarAction::SetTool(None));
            }
            WindowEvent::RedrawRequested => {
                let (state, style, scale) = (&self.state, self.style, self.win.scale());
                self.win
                    .draw(|buf, w, h| render_toolbar(buf, w, h, state, &style, scale));
            }
            WindowEvent::Resized(_) => self.win.window.request_redraw(),
            _ => {}
        }
        None
    }
}
