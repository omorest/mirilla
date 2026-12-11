//! Mirilla: share only a region of your screen in any video-call app.

#![forbid(unsafe_code)]
// A Windows release build opens no console window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use mirilla_core::ShareConfig;
use mirilla_core::flow::ExitReport;
use winit::event_loop::EventLoop;

use mirilla_app::app::{App, AppEvent};
use mirilla_app::platform;

fn main() {
    let event_loop = match EventLoop::<AppEvent>::with_user_event().build() {
        Ok(el) => el,
        Err(e) => {
            eprintln!("error: could not start the event loop: {e}");
            std::process::exit(1);
        }
    };
    let config = ShareConfig {
        // MIRILLA_RENDER=cpu forces the portable renderer (useful to compare).
        zero_copy: std::env::var("MIRILLA_RENDER").as_deref() != Ok("cpu"),
        // MIRILLA_SHOW_OUTPUT=1 keeps the shared window visible (debugging).
        show_output_window: std::env::var("MIRILLA_SHOW_OUTPUT").as_deref() == Ok("1"),
        ..ShareConfig::default()
    };
    let mut app = App::new(
        platform::capturer(),
        config,
        event_loop.create_proxy(),
        platform::last_region(),
    );
    let result = event_loop.run_app(&mut app);
    let failure = app.take_failure();
    // Close our windows (the overlay covers the whole screen) before any error dialog.
    drop(app);
    if let Err(e) = result {
        eprintln!("error: {e}");
        platform::show_error("Mirilla could not start", &e.to_string(), false);
        std::process::exit(1);
    }
    if let Some(failure) = failure {
        // Asking the OS shows its prompt, so only ask when the permission is the problem.
        let first_request = failure.permission && platform::os_prompts_for_permission();
        match failure.report(first_request) {
            ExitReport::SystemPrompt => {}
            ExitReport::PermissionDialog => platform::show_error(
                "Mirilla needs screen recording permission",
                platform::PERMISSION_HINT,
                true,
            ),
            ExitReport::ErrorDialog(message) => {
                platform::show_error("Mirilla could not start", &message, false);
            }
        }
        std::process::exit(1);
    }
}
