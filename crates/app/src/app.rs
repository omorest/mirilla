//! Application flow: Loading → Selecting → Sharing (→ Selecting again on "R").

use std::sync::Arc;

use mirilla_core::flow::{Failure, Flow, FlowEffect, FlowInput};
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

pub struct App {
    capturer: Arc<dyn ScreenCapturer>,
    config: ShareConfig,
    proxy: EventLoopProxy<AppEvent>,
    /// Which phase the app is in and what comes next.
    flow: Flow,
    /// The screenshot that just arrived, until the selection is opened over it.
    screenshot: Option<(DisplayInfo, Frame)>,
    overlay: Option<Box<Overlay>>,
    view: Option<Box<ShareView>>,
}

impl App {
    pub fn new(
        capturer: Arc<dyn ScreenCapturer>,
        config: ShareConfig,
        proxy: EventLoopProxy<AppEvent>,
        last_region: Option<Rect>,
    ) -> Self {
        Self {
            capturer,
            config,
            proxy,
            flow: Flow::new(last_region),
            screenshot: None,
            overlay: None,
            view: None,
        }
    }

    /// The error that made the app exit, for `main` to report once the windows are gone.
    pub fn take_failure(&mut self) -> Option<Failure> {
        self.flow.take_failure()
    }

    /// Let the flow decide, then do what it says.
    fn dispatch(&mut self, event_loop: &ActiveEventLoop, input: FlowInput) {
        for effect in self.flow.handle(input) {
            match effect {
                FlowEffect::TakeScreenshot => self.take_screenshot(),
                FlowEffect::OpenSelection { initial } => self.open_selection(event_loop, initial),
                FlowEffect::StartSharing(region) => self.start_sharing(event_loop, region),
                FlowEffect::RememberRegion(region) => platform::remember_region(region),
                FlowEffect::Exit => event_loop.exit(),
            }
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, msg: &str) {
        eprintln!("error: {msg}");
        self.dispatch(event_loop, FlowInput::Failed(Failure::new(msg)));
    }

    fn fail_capture(&mut self, event_loop: &ActiveEventLoop, e: CaptureError) {
        eprintln!("error: {e}");
        if !platform::PERMISSION_HINT.is_empty() {
            eprintln!(
                "\nIf this is a permissions problem:\n  {}",
                platform::PERMISSION_HINT
            );
        }
        self.dispatch(event_loop, FlowInput::Failed(Failure::from(&e)));
    }

    /// Close whatever is open and take a fresh screenshot off the UI thread.
    fn take_screenshot(&mut self) {
        // Dropping the windows also stops the capture.
        self.overlay = None;
        self.view = None;
        let capturer = self.capturer.clone();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let result = capturer
                .primary_display()
                .and_then(|d| capturer.screenshot(d.id).map(|shot| (d, shot)));
            let _ = proxy.send_event(AppEvent::ScreenshotReady(result));
        });
    }

    fn open_selection(&mut self, event_loop: &ActiveEventLoop, initial: Option<Rect>) {
        let Some((display, shot)) = self.screenshot.take() else {
            return self.fail(event_loop, "no screenshot to select a region on");
        };
        match Overlay::new(event_loop, display, &shot, initial, &self.config) {
            Ok(overlay) => {
                println!(
                    "Move/resize the rectangle (or drag to draw a new one) · ✓ or Enter to share · ✕ or Esc to quit"
                );
                self.overlay = Some(Box::new(overlay));
            }
            Err(e) => self.fail(
                event_loop,
                &format!("could not open the selection overlay: {e}"),
            ),
        }
    }

    fn start_sharing(&mut self, event_loop: &ActiveEventLoop, region: Rect) {
        // Close the overlay first.
        let Some(display) = self.overlay.take().map(|o| o.display().clone()) else {
            return self.fail(event_loop, "no display to share");
        };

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
        self.view = Some(Box::new(view));
    }
}

impl ApplicationHandler<AppEvent> for App {
    /// After each batch of events: run time-based updates and sleep until the next one
    /// (e.g. a drawing that has to fade). With nothing scheduled the app just waits for input.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = std::time::Instant::now();
        let wakeup = self.view.as_mut().and_then(|view| {
            view.tick(now);
            view.next_wakeup(now)
        });
        event_loop.set_control_flow(match wakeup {
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        });
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.dispatch(event_loop, FlowInput::Started);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::FrameReady => {
                if let Some(view) = &self.view {
                    view.frame_ready();
                }
            }
            AppEvent::ScreenshotReady(Err(e)) => self.fail_capture(event_loop, e),
            AppEvent::ScreenshotReady(Ok(screenshot)) => {
                self.screenshot = Some(screenshot);
                self.dispatch(event_loop, FlowInput::ScreenshotReady);
                // Not wanted any more if the flow has moved on.
                self.screenshot = None;
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let input = if let Some(overlay) = self.overlay.as_mut().filter(|o| o.id() == id) {
            match overlay.handle(&event) {
                OverlayAction::None => return,
                OverlayAction::Cancelled => FlowInput::SelectionCancelled,
                OverlayAction::Confirmed(region) => FlowInput::RegionConfirmed(region),
            }
        } else if let Some(view) = self.view.as_mut().filter(|v| v.owns(id)) {
            match view.handle(event_loop, id, &event) {
                ShareAction::None => return,
                ShareAction::RegionSettled(region) => FlowInput::RegionMoved(region),
                ShareAction::Reselect => FlowInput::Reselect,
                ShareAction::Quit => FlowInput::Quit,
            }
        } else {
            return;
        };
        self.dispatch(event_loop, input);
    }
}
