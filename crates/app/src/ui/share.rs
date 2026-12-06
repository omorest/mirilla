//! While sharing:
//! - the **output window** (what you pick in Zoom/Meet/Teams), parked off-screen by default;
//! - a coloured **border** around the shared region;
//! - a **floating menu** next to the region (Move / Resize / Stop);
//! - a translucent **editor** over the region while Move/Resize is active;
//! - a see-through **drawing** layer over the region (the only window of ours that is
//!   captured, so the call sees the annotations).
//!
//! The region can change at any time; the output window is only resized, never recreated,
//! so the call keeps sharing it.

use std::error::Error;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mirilla_core::geometry::{output_window_size, place_output_window};
use mirilla_core::render::{blit_fit, fill};
use mirilla_core::toolbar::{Tool, ToolbarAction, toolbar_position};
use mirilla_core::vector::rounded_frame;
use mirilla_core::{
    CaptureSession, DisplayInfo, FrameOutput, LatestFrame, Point, Rect, ShareConfig, Size,
};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::Key;
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{Window, WindowId, WindowLevel};

use crate::platform::AlphaSurface;

use super::draw_window::{DrawEvent, DrawWindow};
use super::editor::{Editor, EditorEvent};
use super::pixel_window::PixelWindow;
use super::toolbar_window::ToolbarWindow;
use crate::platform;

pub const OUTPUT_TITLE: &str = "Mirilla — share this window";

/// Approximate title-bar height, so placement keeps the whole window clear of the region.
const TITLE_BAR: f64 = 28.0;
const GAP: f64 = 16.0;
/// Pixels of the parked output window left on screen (fully off-screen windows may stop
/// being rendered).
const PARKED_VISIBLE: f64 = 2.0;
/// Don't reconfigure the capture more often than this while dragging.
const CAPTURE_UPDATE_INTERVAL: Duration = Duration::from_millis(33);

pub enum ShareAction {
    None,
    Reselect,
    Quit,
}

/// How frames reach the output window.
enum Output {
    /// The capture backend draws straight into the window (zero-copy, GPU only).
    Native(Rc<Window>),
    /// The backend pushes pixels and we draw them on the CPU (portable fallback).
    Pixels {
        win: PixelWindow,
        frames: Arc<LatestFrame>,
    },
}

impl Output {
    fn window(&self) -> &Window {
        match self {
            Output::Native(w) => w,
            Output::Pixels { win, .. } => &win.window,
        }
    }
}

pub struct ShareView {
    config: ShareConfig,
    display: DisplayInfo,
    /// Shared region, display-local points.
    region: Rect,
    output: Output,
    /// Global top-left of the left-most monitor, where the output window is parked.
    park: Option<Point>,
    border: Border,
    toolbar: ToolbarWindow,
    editor: Option<Editor>,
    draw: DrawWindow,
    /// Whether the drawing window has been added to the capture yet.
    draw_captured: bool,
    session: Option<Box<dyn CaptureSession>>,
    last_capture_update: Instant,
    capture_dirty: bool,
    /// Problems already shown to the user, indexed by [`Problem`].
    warned: [bool; 3],
}

/// Something that went wrong while sharing without stopping it.
#[derive(Clone, Copy)]
enum Problem {
    Editor,
    Drawing,
    Region,
}

impl ShareView {
    /// Create the windows. Capture is attached afterwards with [`Self::attach`], so our own
    /// windows already exist when the backend builds its "exclude this app" filter.
    ///
    /// `direct`: the backend can present into the window itself (zero-copy). Otherwise frames
    /// arrive as pixels and `notify` is called from the capture thread when one is ready.
    pub fn new(
        event_loop: &ActiveEventLoop,
        display: &DisplayInfo,
        region: Rect,
        direct: bool,
        notify: impl Fn() + Send + Sync + 'static,
        config: &ShareConfig,
    ) -> Result<Self, Box<dyn Error>> {
        let origin = display.bounds.origin();

        let border = Border::new(event_loop)?;

        let size = output_size(&region, display, config);
        let park = (!config.show_output_window).then(|| leftmost_monitor(event_loop));
        let mut attrs = Window::default_attributes()
            .with_title(OUTPUT_TITLE)
            .with_inner_size(LogicalSize::new(size.width, size.height));
        attrs = match park {
            Some(p) => attrs
                .with_decorations(false)
                .with_position(LogicalPosition::new(p.x - size.width + PARKED_VISIBLE, p.y)),
            None => {
                let outer = Size::new(size.width, size.height + TITLE_BAR);
                let pos = place_output_window(&display.local_bounds(), &region, outer, GAP);
                attrs.with_position(LogicalPosition::new(origin.x + pos.x, origin.y + pos.y))
            }
        };
        let output = if direct {
            Output::Native(Rc::new(event_loop.create_window(attrs)?))
        } else {
            let win = PixelWindow::new(event_loop, attrs)?;
            win.window.request_redraw();
            Output::Pixels {
                win,
                frames: Arc::new(LatestFrame::new(notify)),
            }
        };

        // Created before the toolbar so the toolbar stays above it.
        let draw = DrawWindow::new(event_loop, display, region, config)?;
        let toolbar = ToolbarWindow::new(event_loop, Point::default(), config)?;

        let view = Self {
            config: config.clone(),
            display: display.clone(),
            region,
            output,
            park,
            border,
            toolbar,
            editor: None,
            draw,
            draw_captured: false,
            session: None,
            last_capture_update: Instant::now(),
            capture_dirty: false,
            warned: [false; 3],
        };
        view.place_borders();
        view.place_toolbar();
        Ok(view)
    }

    /// Where the capture backend should deliver frames for this view.
    pub fn frame_output(&self) -> Result<FrameOutput, Box<dyn Error>> {
        Ok(match &self.output {
            Output::Native(w) => FrameOutput::Window(w.window_handle()?.as_raw()),
            Output::Pixels { frames, .. } => FrameOutput::Pixels(frames.clone()),
        })
    }

    pub fn is_zero_copy(&self) -> bool {
        matches!(self.output, Output::Native(_))
    }

    pub fn attach(&mut self, session: Box<dyn CaptureSession>) {
        self.session = Some(session);
    }

    pub fn owns(&self, id: WindowId) -> bool {
        self.output.window().id() == id
            || self.toolbar.id() == id
            || self.draw.id() == id
            || self.editor.as_ref().is_some_and(|e| e.id() == id)
            || self.border.window.id() == id
    }

    pub fn frame_ready(&self) {
        self.output.window().request_redraw();
    }

    pub fn handle(
        &mut self,
        event_loop: &ActiveEventLoop,
        id: WindowId,
        event: &WindowEvent,
    ) -> ShareAction {
        if self.border.window.id() == id {
            if matches!(event, WindowEvent::ScaleFactorChanged { .. }) {
                self.place_borders();
            }
            return ShareAction::None;
        }
        if self.draw.id() == id {
            if let DrawEvent::Exit = self.draw.handle(event) {
                self.leave_tool();
            }
            return ShareAction::None;
        }
        if self.toolbar.id() == id {
            let Some(action) = self.toolbar.handle(event) else {
                return ShareAction::None;
            };
            let result = self.on_toolbar(event_loop, action);
            // Clicking the menu steals keyboard focus; hand it back so Esc / ⌘Z keep
            // working in the tool you're using.
            self.focus_active_tool();
            return result;
        }
        if let Some(editor) = self.editor.as_mut().filter(|e| e.id() == id) {
            match editor.handle(event) {
                EditorEvent::None => {}
                EditorEvent::Changed(r) => self.set_region(r, false),
                EditorEvent::Released(r) => self.set_region(r, true),
                EditorEvent::Exit => self.leave_tool(),
            }
            return ShareAction::None;
        }
        self.handle_output(event)
    }

    fn on_toolbar(&mut self, event_loop: &ActiveEventLoop, action: ToolbarAction) -> ShareAction {
        match action {
            ToolbarAction::Relayout => self.place_toolbar(),
            ToolbarAction::Stop => return ShareAction::Quit,
            ToolbarAction::ClearDrawing => self.draw.clear(),
            ToolbarAction::SetFade(fade) => self.draw.set_fade(fade),
            ToolbarAction::SetTool(None) => {
                self.close_editor();
                self.draw.set_active(false);
                self.place_toolbar();
            }
            ToolbarAction::SetTool(Some(Tool::Draw)) => {
                self.close_editor();
                self.include_drawing_in_capture();
                self.draw.set_active(true);
            }
            ToolbarAction::SetTool(Some(tool)) => {
                self.draw.set_active(false);
                let Some(mode) = tool.edit_mode() else {
                    return ShareAction::None;
                };
                match &mut self.editor {
                    Some(editor) => editor.set_mode(mode),
                    None => match Editor::new(
                        event_loop,
                        &self.display,
                        self.region,
                        mode,
                        &self.config,
                    ) {
                        Ok(e) => self.editor = Some(e),
                        Err(e) => self.warn(Problem::Editor, &*e),
                    },
                }
            }
        }
        ShareAction::None
    }

    /// Time-based updates (fading drawings). Call when [`Self::next_wakeup`] is reached.
    pub fn tick(&mut self, now: Instant) {
        self.draw.tick(now);
    }

    /// When the view next needs [`Self::tick`]; `None` = only on input.
    pub fn next_wakeup(&self, now: Instant) -> Option<Instant> {
        self.draw.next_wakeup(now)
    }

    fn focus_active_tool(&self) {
        match self.toolbar.state.tool() {
            Some(Tool::Draw) => self.draw.focus(),
            Some(_) => {
                if let Some(editor) = &self.editor {
                    editor.focus();
                }
            }
            None => {}
        }
    }

    /// Leave whatever tool is active (Esc / Enter).
    fn leave_tool(&mut self) {
        self.toolbar.state.clear_tool();
        self.toolbar.redraw_later();
        self.draw.set_active(false);
        self.close_editor();
    }

    /// Our app is excluded from the capture; let the drawing window through. Done when the
    /// Draw tool is first used (by then the window server surely knows the window).
    fn include_drawing_in_capture(&mut self) {
        if self.draw_captured {
            return;
        }
        let (Some(id), Some(session)) = (self.draw.platform_id(), &mut self.session) else {
            return;
        };
        match session.set_visible_windows(&[id]) {
            Ok(()) => self.draw_captured = true,
            Err(e) => self.warn(Problem::Drawing, &e),
        }
    }

    fn close_editor(&mut self) {
        self.editor = None;
        self.sync_capture(true);
    }

    fn handle_output(&mut self, event: &WindowEvent) -> ShareAction {
        match event {
            WindowEvent::RedrawRequested => {
                if let Output::Pixels { win, frames } = &mut self.output {
                    let bg = self.config.letterbox;
                    win.draw(|buf, w, h| {
                        frames.with_latest(|frame| match frame {
                            Some(f) => blit_fit(&f.view(), buf, w, h, bg),
                            None => fill(buf, bg),
                        })
                    });
                }
            }
            WindowEvent::Resized(_) => self.output.window().request_redraw(),
            WindowEvent::CloseRequested => return ShareAction::Quit,
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key: Key::Character(c),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => match c.as_str() {
                "r" | "R" => return ShareAction::Reselect,
                "q" | "Q" => return ShareAction::Quit,
                _ => {}
            },
            _ => {}
        }
        ShareAction::None
    }

    /// Apply a new region everywhere. `final_update` forces the capture to follow now
    /// (end of a drag); otherwise capture updates are throttled.
    fn set_region(&mut self, region: Rect, final_update: bool) {
        if region != self.region {
            self.region = region;
            self.place_borders();
            self.place_toolbar();
            self.draw.place(region);
            self.resize_output();
            self.capture_dirty = true;
        }
        self.sync_capture(final_update);
    }

    fn sync_capture(&mut self, force: bool) {
        if !self.capture_dirty {
            return;
        }
        if !force && self.last_capture_update.elapsed() < CAPTURE_UPDATE_INTERVAL {
            return;
        }
        if let Some(session) = &mut self.session
            && let Err(e) = session.set_region(self.region)
        {
            self.warn(Problem::Region, &e);
        }
        self.capture_dirty = false;
        self.last_capture_update = Instant::now();
    }

    /// Tell the user, once per kind: started from Finder there is no terminal to read.
    fn warn(&mut self, problem: Problem, detail: &dyn std::fmt::Display) {
        let (title, message) = match problem {
            Problem::Editor => (
                "Move and resize are not available",
                "Mirilla couldn't open the region editor.",
            ),
            Problem::Drawing => (
                "Your drawings may not be visible in the call",
                "Mirilla couldn't add the drawing layer to what it shares.",
            ),
            Problem::Region => (
                "The shared region could not be updated",
                "The call may still see the previous region. If it doesn't match the violet border, stop sharing and start again.",
            ),
        };
        eprintln!("warning: {title}: {detail}");
        let seen = &mut self.warned[problem as usize];
        if !*seen {
            *seen = true;
            platform::show_warning(title, &format!("{message}\n\n({detail})"));
        }
    }

    fn global(&self, r: Rect) -> Rect {
        let o = self.display.bounds.origin();
        r.translate(o.x, o.y)
    }

    fn place_borders(&self) {
        self.border.place(&self.global(self.region), &self.config);
    }

    fn place_toolbar(&self) {
        // Keep it inside the usable area: under the menu bar or the Dock it can't be clicked.
        let o = self.display.bounds.origin();
        let usable = platform::work_area(self.display.bounds).translate(-o.x, -o.y);
        let local = toolbar_position(
            &self.region,
            &usable,
            self.toolbar.size(),
            self.config.border_thickness,
        );
        self.toolbar.place(Point::new(o.x + local.x, o.y + local.y));
    }

    fn resize_output(&self) {
        let size = output_size(&self.region, &self.display, &self.config);
        let window = self.output.window();
        let _ = window.request_inner_size(LogicalSize::new(size.width, size.height));
        if let Some(p) = self.park {
            window.set_outer_position(LogicalPosition::new(p.x - size.width + PARKED_VISIBLE, p.y));
        }
    }
}

/// The "you are sharing this" indicator: one see-through, click-through window framing the
/// region with a rounded ring. Not captured, so the call never sees it.
struct Border {
    window: Window,
    surface: Option<AlphaSurface>,
}

impl Border {
    fn new(event_loop: &ActiveEventLoop) -> Result<Self, Box<dyn Error>> {
        let attrs = Window::default_attributes()
            .with_title("Mirilla border")
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(true)
            .with_active(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_inner_size(LogicalSize::new(1.0, 1.0));
        let window = event_loop.create_window(platform::indicator_attributes(attrs))?;
        // Clicks go through to whatever is underneath.
        let _ = window.set_cursor_hittest(false);
        let surface = AlphaSurface::new(&window);
        Ok(Self { window, surface })
    }

    /// Frame `region` (global logical points) from the outside.
    fn place(&self, region: &Rect, config: &ShareConfig) {
        let t = config.border_thickness;
        let (w, h) = (region.width + 2.0 * t, region.height + 2.0 * t);
        self.window
            .set_outer_position(LogicalPosition::new(region.x - t, region.y - t));
        let _ = self.window.request_inner_size(LogicalSize::new(w, h));
        let Some(surface) = &self.surface else { return };
        let scale = self.window.scale_factor();
        let (pw, ph) = ((w * scale).round() as u32, (h * scale).round() as u32);
        let rgba = rounded_frame(
            pw,
            ph,
            t * scale,
            config.corner_radius * scale,
            config.accent,
        );
        surface.show(pw, ph, &rgba);
    }
}

impl Drop for ShareView {
    fn drop(&mut self) {
        // Stop capture (and detach any native layer) before the windows go away.
        if let Some(mut s) = self.session.take() {
            s.stop();
        }
    }
}

/// Size of the shared window. Parked off-screen it matches the region 1:1 (full quality:
/// call apps capture and encode the window at this size). Only when it's shown on screen
/// is it capped, so it doesn't cover the desktop.
fn output_size(region: &Rect, display: &DisplayInfo, config: &ShareConfig) -> Size {
    if !config.show_output_window {
        return region.size();
    }
    let max = Size::new(
        display.bounds.width * config.max_output_fraction,
        display.bounds.height * config.max_output_fraction,
    );
    output_window_size(region.size(), max)
}

/// Global logical top-left of the left-most monitor (+ a small offset down), used to park
/// the output window just past the left edge of the desktop.
fn leftmost_monitor(event_loop: &ActiveEventLoop) -> Point {
    event_loop
        .available_monitors()
        .map(|m| m.position().to_logical::<f64>(m.scale_factor()))
        .min_by(|a, b| a.x.total_cmp(&b.x))
        .map(|p| Point::new(p.x, p.y + 80.0))
        .unwrap_or(Point::new(0.0, 80.0))
}
