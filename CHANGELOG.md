# Changelog

All notable changes to Mirilla are documented here.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

First public version (0.1.0, macOS 14+).

### Added

- Pick a region with a movable, resizable default rectangle (or the last one used); confirm with ✓ / `Enter`, cancel with ✕ / `Esc`.
- Share it in any call app through the window "Mirilla — share this window", parked off-screen, at the region's full Retina resolution in sRGB.
- Zero-copy capture on macOS: ScreenCaptureKit frames (IOSurfaces) go straight to the shared window (~1% CPU).
- Floating `⋯` menu next to the region: move or resize it live without interrupting the call, and stop sharing.
- Draw over the region, visible to everyone in the call, with undo and clear. Strokes fade out after 10 s by default, or stay until cleared.
- Rounded, anti-aliased selection, sharing border and menu, with [Lucide](https://lucide.dev) icons.
- A native dialog when Mirilla can't start, with a shortcut to System Settings if screen recording permission is missing.
- An app icon (light and dark on macOS 26), `make build-dev-app` to build "Mirilla Dev.app" for trying changes, and `make build-release-installer` to build the signed, notarized `.dmg`.
- A warning when something goes wrong while sharing without stopping it (drawings not reaching the call, the region not updating, the editor not opening), shown once per problem.
