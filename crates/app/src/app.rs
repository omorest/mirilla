//! Application flow: Loading → Selecting → Sharing (→ Selecting again on "R").

use std::sync::Arc;

use mirilla_core::{
    CaptureError, CaptureRequest, DisplayInfo, Frame, Rect, ScreenCapturer, ShareConfig,
};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::window::WindowId;

use crate::platform;
use crate::ui::overlay::{Overlay, OverlayAction};
use crate::ui::share::{OUTPUT_TITLE, ShareAction, ShareView};

/// Events posted to the UI thread from background threads.
pub enum AppEvent {
    ScreenshotReady(Result<(DisplayInfo, Frame), CaptureError>),
    FrameReady,
}

enum Phase {
    Starting,
    /// Waiting for the background screenshot.
    Loading,
    Selecting(Box<Overlay>),
    Sharing(Box<ShareView>),
}

pub struct App {
    capturer: Arc<dyn ScreenCapturer>,
    config: ShareConfig,
    proxy: EventLoopProxy<AppEvent>,
    phase: Phase,
    /// Last shared region, offered again when reselecting.
    last_region: Option<Rect>,
    /// Why the app is exiting, if it is because of an error.
    failure: Option<Failure>,
}

impl App {
    pub fn new(
        capturer: Arc<dyn ScreenCapturer>,
        config: ShareConfig,
        proxy: EventLoopProxy<AppEvent>,
    ) -> Self {
        Self {
            capturer,
            config,
            proxy,
            phase: Phase::Starting,
            last_region: None,
            failure: None,
        }
    }

    /// The error that made the app exit, for `main` to report once the windows are gone.
    pub fn take_failure(&mut self) -> Option<Failure> {
        self.failure.take()
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, msg: &str) {
        eprintln!("error: {msg}");
        self.exit_with(event_loop, msg.to_owned(), false);
    }

    fn fail_capture(&mut self, event_loop: &ActiveEventLoop, e: CaptureError) {
        eprintln!("error: {e}");
        if !platform::PERMISSION_HINT.is_empty() {
            eprintln!(
                "\nIf this is a permissions problem:\n  {}",
                platform::PERMISSION_HINT
            );
        }
        let permission = matches!(e, CaptureError::PermissionDenied(_));
        self.exit_with(event_loop, e.to_string(), permission);
    }

    fn exit_with(&mut self, event_loop: &ActiveEventLoop, message: String, permission: bool) {
        // Keep the first error: later ones are usually its consequences.
        self.failure.get_or_insert(Failure {
            message,
            permission,
        });
        event_loop.exit();
    }

    /// Close whatever is open and take a fresh screenshot off the UI thread.
    fn begin_selection(&mut self) {
        self.phase = Phase::Loading; // drops previous windows / stops capture
        let capturer = self.capturer.clone();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let result = capturer
                .primary_display()
                .and_then(|d| capturer.screenshot(d.id).map(|shot| (d, shot)));
            let _ = proxy.send_event(AppEvent::ScreenshotReady(result));
        });
    }

    fn start_sharing(&mut self, event_loop: &ActiveEventLoop, display: DisplayInfo, region: Rect) {
        self.phase = Phase::Loading; // close the overlay first
        self.last_region = Some(region);

        let proxy = self.proxy.clone();
        let notify = move || {
            let _ = proxy.send_event(AppEvent::FrameReady);
        };
        let direct = self.config.zero_copy && self.capturer.supports_window_output();
        let view = ShareView::new(event_loop, &display, region, direct, notify, &self.config);
        let mut view = match view {
            Ok(v) => v,
            Err(e) => return self.fail(event_loop, &format!("could not create windows: {e}")),
        };
        let output = match view.frame_output() {
            Ok(o) => o,
            Err(e) => return self.fail(event_loop, &format!("no native window handle: {e}")),
        };
        let request = CaptureRequest {
            display: display.id,
            region,
            fps: self.config.fps,
            show_cursor: self.config.show_cursor,
        };
        match self.capturer.start(request, output) {
            Ok(session) => view.attach(session),
            Err(e) => return self.fail_capture(event_loop, e),
        }
        println!(
            "Sharing {}x{} pt at ({}, {}) [{}]. In your call, share the window \"{OUTPUT_TITLE}\".\n  Use the floating ⋯ menu next to the region to move, resize or stop.",
            region.width,
            region.height,
            region.x,
            region.y,
            if view.is_zero_copy() {
                "zero-copy GPU"
            } else {
                "CPU render"
            },
        );
        self.phase = Phase::Sharing(Box::new(view));
    }
}

impl ApplicationHandler<AppEvent> for App {
    /// After each batch of events: run time-based updates and sleep until the next one
    /// (e.g. a drawing that has to fade). With nothing scheduled the app just waits for input.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = std::time::Instant::now();
        let wakeup = match &mut self.phase {
            Phase::Sharing(view) => {
                view.tick(now);
                view.next_wakeup(now)
            }
            _ => None,
        };
        event_loop.set_control_flow(match wakeup {
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        });
    }

    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {
        if matches!(self.phase, Phase::Starting) {
            self.begin_selection();
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::FrameReady => {
                if let Phase::Sharing(view) = &self.phase {
                    view.frame_ready();
                }
            }
            AppEvent::ScreenshotReady(Err(e)) => self.fail_capture(event_loop, e),
            AppEvent::ScreenshotReady(Ok((display, shot))) => {
                if !matches!(self.phase, Phase::Loading) {
                    return;
                }
                match Overlay::new(event_loop, display, &shot, self.last_region, &self.config) {
                    Ok(o) => {
                        println!(
                            "Move/resize the rectangle (or drag to draw a new one) · ✓ or Enter to share · ✕ or Esc to quit"
                        );
                        self.phase = Phase::Selecting(Box::new(o));
                    }
                    Err(e) => self.fail(
                        event_loop,
                        &format!("could not open the selection overlay: {e}"),
                    ),
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        match &mut self.phase {
            Phase::Selecting(overlay) if overlay.id() == id => match overlay.handle(&event) {
                OverlayAction::None => {}
                OverlayAction::Cancelled => event_loop.exit(),
                OverlayAction::Confirmed(region) => {
                    let display = overlay.display().clone();
                    self.start_sharing(event_loop, display, region);
                }
            },
            Phase::Sharing(view) if view.owns(id) => match view.handle(event_loop, id, &event) {
                ShareAction::None => {}
                ShareAction::Reselect => self.begin_selection(),
                ShareAction::Quit => event_loop.exit(),
            },
            _ => {}
        }
    }
}

/// Why the app is exiting with an error.
pub struct Failure {
    pub message: String,
    /// Screen recording permission is missing (the fix is in System Settings).
    pub permission: bool,
}
