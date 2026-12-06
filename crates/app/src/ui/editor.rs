//! Translucent accent veil over the shared region while the Move or Resize tool is active.
//! The drag logic is `mirilla_core::selection` (in Move/Resize mode); this is only the view.

use std::error::Error;

use mirilla_core::render::render_editor;
use mirilla_core::selection::{
    EditMode, HANDLE_GRAB, Handle, Hit, Selection, SelectionInput, SelectionOutcome,
};
use mirilla_core::{DisplayInfo, Point, Rect, ShareConfig};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{ElementState, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Window, WindowId, WindowLevel};

use super::pixel_window::PixelWindow;
use crate::platform;

pub enum EditorEvent {
    None,
    /// Region changed mid-drag (display-local points).
    Changed(Rect),
    /// Drag finished.
    Released(Rect),
    /// Esc / Enter: leave the tool.
    Exit,
}

pub struct Editor {
    win: PixelWindow,
    selection: Selection,
    /// Global origin of the display, in points.
    display_origin: Point,
    /// The window's frame, display-local (region + grab margin).
    frame: Rect,
    /// Cursor, display-local.
    cursor: Point,
    accent: u32,
    radius: f64,
}

fn frame_for(region: &Rect) -> Rect {
    let g = HANDLE_GRAB;
    Rect::new(
        region.x - g,
        region.y - g,
        region.width + 2.0 * g,
        region.height + 2.0 * g,
    )
}

impl Editor {
    pub fn new(
        event_loop: &ActiveEventLoop,
        display: &DisplayInfo,
        region: Rect,
        mode: EditMode,
        config: &ShareConfig,
    ) -> Result<Self, Box<dyn Error>> {
        let origin = display.bounds.origin();
        let frame = frame_for(&region);
        let attrs = Window::default_attributes()
            .with_title("Mirilla editor")
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(true)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_position(LogicalPosition::new(origin.x + frame.x, origin.y + frame.y))
            .with_inner_size(LogicalSize::new(frame.width, frame.height));
        let win = PixelWindow::new(event_loop, platform::indicator_attributes(attrs))?;
        platform::set_window_alpha(&win.window, config.editor_opacity);
        // The veil extends HANDLE_GRAB past the region, so its corners round a bit more.
        platform::round_corners(&win.window, config.corner_radius + HANDLE_GRAB);
        win.window.focus_window();
        win.window.request_redraw();
        Ok(Self {
            win,
            selection: Selection::new(display.local_bounds(), config.min_selection, Some(region))
                .with_mode(mode),
            display_origin: origin,
            frame,
            cursor: Point::default(),
            accent: config.accent,
            radius: config.corner_radius,
        })
    }

    pub fn id(&self) -> WindowId {
        self.win.id()
    }

    /// Give keyboard focus back (Esc, Enter) after clicking the floating menu.
    pub fn focus(&self) {
        self.win.window.focus_window();
    }

    pub fn set_mode(&mut self, mode: EditMode) {
        self.selection.set_mode(mode);
        self.win.window.request_redraw();
    }

    fn place(&mut self, region: &Rect) {
        self.frame = frame_for(region);
        let o = self.display_origin;
        self.win
            .window
            .set_outer_position(LogicalPosition::new(o.x + self.frame.x, o.y + self.frame.y));
        let _ = self
            .win
            .window
            .request_inner_size(LogicalSize::new(self.frame.width, self.frame.height));
        self.win.window.request_redraw();
    }

    pub fn handle(&mut self, event: &WindowEvent) -> EditorEvent {
        let input = match event {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f64>(self.win.scale());
                self.cursor = Point::new(self.frame.x + p.x, self.frame.y + p.y);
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
                        logical_key: Key::Named(NamedKey::Escape | NamedKey::Enter),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => return EditorEvent::Exit,
            WindowEvent::RedrawRequested => {
                self.redraw();
                None
            }
            WindowEvent::Resized(_) => {
                self.win.window.request_redraw();
                None
            }
            _ => None,
        };
        let Some(input) = input else {
            return EditorEvent::None;
        };

        let before = self.selection.rect();
        let released = matches!(input, SelectionInput::Release(_)) && self.selection.is_dragging();
        if let SelectionOutcome::Cancelled = self.selection.handle(input) {
            return EditorEvent::Exit;
        }
        self.win.window.set_cursor(cursor_for(
            self.selection.mode(),
            self.selection.hit_test(self.cursor),
        ));
        let after = self.selection.rect();
        if after != before {
            self.place(&after);
        }
        if released {
            EditorEvent::Released(after)
        } else if after != before {
            EditorEvent::Changed(after)
        } else {
            EditorEvent::None
        }
    }

    fn redraw(&mut self) {
        let scale = self.win.scale();
        let f = self.frame;
        let local = |r: Rect| r.translate(-f.x, -f.y).to_pixels(scale);
        let region = local(self.selection.rect());
        let handles: Vec<_> = if self.selection.mode() == EditMode::Resize {
            self.selection
                .handle_rects()
                .iter()
                .map(|&r| local(r))
                .collect()
        } else {
            Vec::new()
        };
        let (accent, radius) = (self.accent, self.radius);
        self.win.draw(|buf, w, h| {
            render_editor(buf, w, h, region, &handles, accent, scale, radius);
        });
    }
}

fn cursor_for(mode: EditMode, hit: Hit) -> CursorIcon {
    match (mode, hit) {
        (EditMode::Move, Hit::Inside) => CursorIcon::Move,
        (_, Hit::Handle(Handle::N | Handle::S)) => CursorIcon::NsResize,
        (_, Hit::Handle(Handle::E | Handle::W)) => CursorIcon::EwResize,
        (_, Hit::Handle(Handle::NE | Handle::SW)) => CursorIcon::NeswResize,
        (_, Hit::Handle(Handle::NW | Handle::SE)) => CursorIcon::NwseResize,
        _ => CursorIcon::Default,
    }
}
