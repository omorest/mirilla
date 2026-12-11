//! Check screen capture without any UI: lists displays, takes a screenshot and streams a
//! region for 2 seconds, printing frame stats. Run: `make check-capture`

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn main() {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use mirilla_core::{CaptureRequest, FrameOutput, LatestFrame, Rect};

    let cap = mirilla_app::platform::capturer();
    let displays = cap
        .displays()
        .expect("list displays (screen recording permission?)");
    for d in &displays {
        println!(
            "display {} {:?} scale {} primary {}",
            d.id, d.bounds, d.scale, d.is_primary
        );
    }
    let d = cap.primary_display().unwrap();

    let t = Instant::now();
    let shot = cap.screenshot(d.id).expect("screenshot");
    println!(
        "screenshot {}x{} in {:?}",
        shot.width,
        shot.height,
        t.elapsed()
    );

    let frames = Arc::new(LatestFrame::new(|| {}));
    let region = Rect::new(100.0, 100.0, 640.0, 360.0);
    let session = cap
        .start(
            CaptureRequest {
                display: d.id,
                region,
                fps: 30,
                show_cursor: true,
            },
            FrameOutput::Pixels(frames.clone()),
        )
        .expect("start stream");
    std::thread::sleep(Duration::from_secs(2));
    drop(session);
    let (w, h) = frames.with_latest(|f| f.map(|f| (f.width, f.height)).unwrap_or_default());
    println!(
        "stream: {} frames in 2s, last frame {w}x{h} (expected {:?})",
        frames.seq(),
        region.to_pixels(d.scale)
    );
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn main() {}
