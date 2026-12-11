# Architecture

How Mirilla is built, for people working on the code. To set up and run it, see [CONTRIBUTING.md](../CONTRIBUTING.md).

## Layout

```
crates/
├── core/              mirilla-core — shared logic, NO operating-system dependencies
│   ├── capture.rs     ScreenCapturer / CaptureSession traits (the contract for each OS)
│   ├── geometry.rs    Rect, points↔pixels (Retina), letterboxing, window placement, border
│   ├── selection.rs   editable rectangle: move, resize, redraw, confirm
│   ├── toolbar.rs     floating menu: state, layout, hit-testing, placement
│   ├── session.rs     while sharing: active tool, region, when the capture follows (inputs → effects)
│   ├── flow.rs        the app's phases (loading → selecting → sharing) and how an error is reported on exit
│   ├── annotate.rs    drawings: strokes, undo, clear, fading, rasterising (tiny-skia)
│   ├── frame.rs       BGRA frames + LatestFrame (capture → UI mailbox, 1-frame latency)
│   ├── render.rs      software rendering (overlay, menu, scaling)
│   ├── vector.rs      anti-aliased shapes and icons (tiny-skia + resvg)
│   └── config.rs      ShareConfig (fps, colours, sizes, pen, fade delay…)
│
└── app/               mirilla — the windows (winit + softbuffer) and the code for each OS
    ├── app.rs         runs what `flow.rs` decides: screenshot, selection overlay, sharing windows
    ├── ui/            selection overlay, floating menu, editor, drawing layer, output window, border
    ├── platform/      the ONLY place that knows which OS we're on
    │   ├── mod.rs         picks one of the two below when compiling
    │   ├── macos/         everything that talks to macOS: capture (ScreenCaptureKit), dialogs,
    │   │                  permission, window tweaks
    │   ├── windows/       everything that talks to Windows: capture (Windows Graphics Capture),
    │   │                  dialogs, layered windows, keeping our windows out of the capture
    │   │                  (macos/ and windows/ are the only code allowed to use `unsafe`)
    │   └── unsupported.rs the same functions doing nothing, so the app builds elsewhere
    └── assets/icon/   app icon: Mirilla.icon (light and dark, macOS 26+) and Mirilla.icns (macOS 14–15)
```

Two pieces: `core` is *what Mirilla does* and `app` is *how it is shown and connected to the system*. The rest of the app calls `platform::something()` and never knows which OS answers.

**The rule:** `core` never imports anything OS-specific, and the app only talks to `dyn ScreenCapturer`. Decisions live in `core` too: the app reports what happens as inputs and carries out the effects it gets back, without keeping state of its own. `flow.rs` does this for the app's phases and `session.rs` for everything that happens while sharing. Logic that can be tested without a window (geometry, hit-testing, state machines, rendering into buffers) belongs in `core`, with tests.

## The shared window

Mirilla shows the captured region in its own window, titled "Mirilla — share this window", and that window is what you share in the call. It is parked off-screen, with 2 px visible at the left edge, which is enough for Meet, Teams and Zoom to list and capture it.

## Why it's fast

- **Cropping in the compositor:** ScreenCaptureKit receives the region (`sourceRect`) and only delivers those pixels, never the whole screen.
- **Zero-copy on macOS:** each frame arrives as an IOSurface (GPU memory) that is handed straight to the output window's `CALayer`; the CPU never touches a pixel (~1% CPU while sharing). This goes through `FrameOutput::Window`; backends without it use `FrameOutput::Pixels`.
- **Portable CPU path:** the backend hands pixels to the core with a single copy into a mailbox; if the UI falls behind, old frames are overwritten instead of queued.
- **Full quality:** the shared window matches the region 1:1 at Retina resolution, captured in sRGB.
- **No hall-of-mirrors:** Mirilla's own windows are excluded from the capture, except the drawing layer so the call sees your annotations.
- **Small:** a ~3 MB binary.

## Debugging switches

Environment variables read at startup:

| Variable | Effect |
|---|---|
| `MIRILLA_SHOW_OUTPUT=1` | Keep the shared window visible instead of parking it off-screen. |
| `MIRILLA_RENDER=cpu` | Force the portable CPU path instead of zero-copy, to compare them. |

For example: `MIRILLA_SHOW_OUTPUT=1 make run`.

## The app bundle

`scripts/build-app.sh` wraps the binary in a macOS app, in two variants that macOS treats as different apps:

| Variant | App | Bundle identifier | Built by |
|---|---|---|---|
| `dev` | Mirilla Dev | `io.github.omorest.mirilla.dev` | `make build-dev-app` |
| `release` | Mirilla | `io.github.omorest.mirilla` | `make build-release-installer` |

macOS ties the screen recording permission to the bundle identifier *and* the code signature. A locally built "Mirilla" would clash with a downloaded one signed by someone else: the permission would show as granted but not be honoured. As separate apps, the two can be installed side by side. The signing rules are described at the top of the script.

## Windows

`platform/windows/` follows the same contract with Win32 and WinRT (the `windows` crate):

- **Capture:** Windows Graphics Capture streams the whole monitor as a GPU texture; the region is cropped on the GPU and only its pixels are copied to the CPU (`FrameOutput::Pixels`). There is no zero-copy path yet.
- **Leaving our windows out:** every window created through `overlay_attributes` or `indicator_attributes` gets the window class `Mirilla.Hidden` and `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`; `set_visible_windows` lifts it for the drawing layer. The shared window isn't marked, so call apps can capture it.
- **Transparency:** softbuffer can't draw alpha on Windows, so the border and the drawing layer are layered windows updated with `UpdateLayeredWindow`, and the editor uses whole-window alpha. winit rewrites the extended style when a flag changes, so a window subclass keeps `WS_EX_LAYERED` on.
- **No permission:** Windows doesn't ask for one, so `PERMISSION_HINT` is empty.
- **Distribution:** [`release-windows.yml`](../.github/workflows/release-windows.yml) builds a `.zip` with `Mirilla.exe` and attaches it to each GitHub release. It is not code-signed.

## Adding Linux

1. Add a folder `crates/app/src/platform/linux/` next to `macos/`, and select it in [`platform/mod.rs`](../crates/app/src/platform/mod.rs).
2. In it, implement `mirilla_core::ScreenCapturer` with PipeWire through xdg-desktop-portal (Wayland) or XShm (X11).
3. Provide the same functions as `macos/mod.rs`; the list is at the top of `platform/mod.rs`.
4. Add its dependencies under `[target.'cfg(target_os = "linux")'.dependencies]` in `crates/app/Cargo.toml`.

The UI, selection, rendering and flow stay untouched.
