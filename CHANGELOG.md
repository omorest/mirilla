# Changelog

All notable changes to Mirilla are documented here.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Experimental Windows support (Windows 10 version 2004 or later), distributed as a `.zip` that isn't code-signed. It captures with Windows Graphics Capture and copies only the region's pixels to the CPU (no zero-copy path yet).

## [0.2.0] - 2026-12-07

### Added

- Mirilla remembers the last region you shared, including where you left it after moving or resizing, and starts the next selection from it.

## [0.1.0] - 2026-12-07

First public version. For macOS 14 or later, on Apple Silicon.

### Added

- Pick a region with a movable, resizable default rectangle (or the last one used); confirm with ✓ / `Enter`, cancel with ✕ / `Esc`.
- Share it in any call app through the window "Mirilla — share this window", parked off-screen, at the region's full Retina resolution in sRGB.
- Zero-copy capture on macOS: ScreenCaptureKit frames (IOSurfaces) go straight to the shared window (~1% CPU).
- Floating `⋯` menu next to the region: move or resize it live without interrupting the call, and stop sharing.
- Draw over the region, visible to everyone in the call, with undo and clear. Strokes fade out after 10 s by default, or stay until cleared.
- Rounded, anti-aliased selection, sharing border and menu, with [Lucide](https://lucide.dev) icons.
- A native dialog when Mirilla can't start, with a shortcut to System Settings if screen recording permission is missing.
- A signed, notarized app with its own icon (light and dark on macOS 26), installed from a `.dmg`.
- A warning when something goes wrong while sharing without stopping it (drawings not reaching the call, the region not updating, the editor not opening), shown once per problem.
