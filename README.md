# Mirilla - Share part of your screen

[![CI](https://github.com/omorest/mirilla/actions/workflows/ci.yml/badge.svg)](https://github.com/omorest/mirilla/actions/workflows/ci.yml)
[![License: GPL v3+](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)

Share just a region of your screen in any video call app (Google Meet, Microsoft Teams, Zoom, Slack…). Native, fast and open source.

*Mirilla* (pronounced *mee-REE-yah*) is Spanish for the peephole in a door: you only see a small part of what's on the other side.

## How it works

1. **Pick a region.** When Mirilla starts, your screen freezes and dims, and a default rectangle appears (or the last region you used):
   - drag inside it to **move** it,
   - drag its edges or corners to **resize** it,
   - drag outside it to **draw a new one**,
   - press **✓** (or `Enter`) to start sharing. `Esc` cancels.
2. **Share.** A **violet border** shows what you're sharing, and a floating **`⋯` menu** sits next to the region's top-right corner. Tap it to expand:
   - **Draw** (✏️): freehand annotations over the region. **Everyone in the call sees them.** `⌘Z` undoes, `Esc` leaves the tool.
   - **Fading / Fixed** (⏱ / 📌): strokes fade out 10 s after you draw them (default), or stay until cleared. The delay and the default mode live in `config.rs` (`draw_fade_after`, `draw_fade`).
   - **Clear** (🗑): erase all drawings.
   - **Move** (✥): a violet veil covers the region; drag it somewhere else.
   - **Resize** (⤢): drag the edges or corners.
   - **Stop** (✕): stop sharing and quit.

   Tap the tool again, or press `Enter` / `Esc`, to leave it. Changes apply live and **the call is never interrupted**.
3. **In your call,** share the window **"Mirilla — share this window"**. It's parked **off-screen** (2 px visible at the left edge), so you won't see it, but Meet, Teams and Zoom capture it just fine. Run with `MIRILLA_SHOW_OUTPUT=1` to keep it visible.

## Running (macOS 14+)

```sh
cargo run --release
```

The first time, macOS asks for screen recording permission for the app you launched Mirilla from (Terminal, iTerm, Ghostty, VS Code…):
**System Settings → Privacy & Security → Screen & System Audio Recording**. Grant it and **restart that app**.

To check capture without any UI:

```sh
cargo run -p mirilla-platform-macos --example probe
```

To render the UI (menu, selection, a sample drawing) to a PNG:

```sh
cargo run -p mirilla-core --example preview -- out.png
```

### Trying your changes as a real app

```sh
make build-dev-app    # or scripts/build-app.sh
```

This builds `target/dist/Mirilla Dev.app` for the Mac you run it on. As an app, it asks for the screen recording permission under its own name instead of your terminal's.

"Mirilla Dev" is a separate app from the published "Mirilla" (its own name and bundle identifier), so both can be installed side by side, each with its own permission. macOS ties the permission to the identifier and the signature, so a locally built "Mirilla" would clash with a downloaded one.

It is signed with the first "Developer ID Application" certificate in your keychain, then the first "Apple Development" one (set `MIRILLA_SIGN_IDENTITY` to choose), or ad hoc if you have none. Keep using the same certificate: macOS stops honouring the permission when the signer changes, and an ad-hoc signature changes on every build. Nothing is sent to Apple.

### Publishing a version

```sh
make build-release-installer    # or scripts/build-release-installer.sh
```

This builds `target/Mirilla-<version>.dmg` with the published `Mirilla.app` signed for distribution, uploads it to Apple's notary service, waits for the verdict (a few minutes) and staples it, so a downloaded Mirilla opens with a double click. It needs a "Developer ID Application" certificate and notary credentials stored in the keychain; the one-time setup is described at the top of [`scripts/build-release-installer.sh`](scripts/build-release-installer.sh).

Run `make` to list the other shortcuts (`make run`, `make check`…).

The icon sources are in [`crates/app/assets/icon`](crates/app/assets/icon): `Mirilla.icon` (light and dark, macOS 26+; compiling it needs Xcode 26) and `Mirilla.icns` (the fixed icon for macOS 14 and 15).

## Architecture

```
crates/
├── core/              mirilla-core — shared logic, NO operating-system dependencies
│   ├── capture.rs     ScreenCapturer / CaptureSession traits (the contract for each OS)
│   ├── geometry.rs    Rect, points↔pixels (Retina), letterboxing, window placement, border
│   ├── selection.rs   editable rectangle: move, resize, redraw, confirm
│   ├── toolbar.rs     floating menu: state, layout, hit-testing, placement
│   ├── annotate.rs    drawings: strokes, undo, clear, fading, rasterising (tiny-skia)
│   ├── frame.rs       BGRA frames + LatestFrame (capture → UI mailbox, 1-frame latency)
│   ├── render.rs      software rendering (overlay, menu, scaling)
│   ├── vector.rs      anti-aliased shapes and icons (tiny-skia + resvg)
│   └── config.rs      ShareConfig (fps, colours, sizes, pen…)
│
├── platform-macos/    mirilla-platform-macos — ScreenCapturer on top of ScreenCaptureKit
│
└── app/               mirilla (binary) — UI with winit + softbuffer, the same on every OS
    ├── app.rs         flow: Loading → Selecting → Sharing
    ├── ui/            selection overlay, floating menu, editor, drawing layer, output window, border
    └── platform/      the ONLY place that knows which OS we're on (macos.rs, unsupported.rs)
```

**Rule:** `core` never imports anything OS-specific. The app only talks to `dyn ScreenCapturer`.

### Adding Windows or Linux

1. Create `crates/platform-windows` (or `platform-linux`) implementing `mirilla_core::ScreenCapturer`:
   - Windows: Windows Graphics Capture (e.g. the `windows-capture` crate).
   - Linux: PipeWire through xdg-desktop-portal (Wayland) or XShm (X11).
2. Add `crates/app/src/platform/windows.rs` with the same functions as `macos.rs`
   (`capturer`, `overlay_attributes`, `prepare_overlay`, `indicator_attributes`, `set_window_alpha`,
   `round_corners`, `work_area`, `window_id`, `AlphaSurface`, `PERMISSION_HINT`).
3. Add the dependency under `[target.'cfg(target_os = "windows")'.dependencies]` in `crates/app/Cargo.toml`.

The UI, selection, rendering and flow stay untouched.

## Why it's fast

- **Cropping in the compositor:** ScreenCaptureKit receives the region (`sourceRect`) and only delivers those pixels, never the whole screen.
- **Zero-copy on macOS:** each frame arrives as an IOSurface (GPU memory) that is handed straight to the output window's `CALayer`; the CPU never touches a pixel (~1% CPU while sharing). This goes through `FrameOutput::Window`; backends without it use `FrameOutput::Pixels`.
- **Portable CPU path:** the backend hands pixels to the core with a single copy into a mailbox; if the UI falls behind, old frames are overwritten instead of queued. Force it with `MIRILLA_RENDER=cpu cargo run --release` to compare.
- **Full quality:** the shared window matches the region 1:1 at Retina resolution, captured in sRGB.
- **No hall-of-mirrors:** Mirilla's own windows are excluded from the capture, except the drawing layer so the call sees your annotations.
- **Small:** a ~3 MB binary.

## Roadmap

- [x] Move or resize the region live from the floating menu
- [x] Draw over the region (visible in the call), with undo, clear and fading strokes
- [x] [Lucide](https://lucide.dev) icons rendered with resvg/tiny-skia
- [ ] Multiple monitors (currently the main display)
- [ ] Menu bar icon and global shortcut
- [x] `.app` bundle with an app icon (`make build-dev-app`), so the permission belongs to the app itself
- [ ] Notarized releases (Developer ID), so a downloaded Mirilla opens without warnings
- [ ] Windows and Linux backends

## Privacy

Mirilla has no network access and no telemetry, and never saves what it captures: the only thing it writes to disk is one yes/no preference. Details in [PRIVACY.md](PRIVACY.md).

## Contributing

Bug reports, ideas and pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). Mirilla is a personal project maintained in spare time. Changes are listed in the [CHANGELOG](CHANGELOG.md).

## License

Mirilla is free software: you can redistribute it and/or modify it under the terms of the **GNU General Public License v3.0 or later** ([`LICENSE`](LICENSE)). Any distributed version, modified or not, must also be published with its source code under the same license.

Icons are from [Lucide](https://lucide.dev), licensed under ISC ([`crates/core/assets/icons/LICENSE-lucide.txt`](crates/core/assets/icons/LICENSE-lucide.txt)).
