# Privacy

Mirilla records your screen, so here is exactly what it does with it.

## What Mirilla does

- Captures **only the region you select**, and only **while you are sharing**. Before you confirm a region, it takes a single screenshot of the display to show the selection overlay; that image stays in memory.
- Shows the captured region in its own window ("Mirilla — share this window"). Your video-call app is what sends that window to other people, and only if you choose to share it there.
- Keeps everything it captures **in memory**. When you stop sharing, it's gone.

## What Mirilla does not do

- **No network access.** Mirilla never connects to the internet: no servers, no accounts, no update checks.
- **No telemetry, analytics or crash reporting.**
- **No recordings, screenshots or logs are written to disk.** Mirilla saves only these things, and none contains anything from your screen:
  - on macOS, through the standard macOS preferences: whether it has already asked for the screen recording permission (yes or no), so it doesn't show its own dialog next to the macOS prompt;
  - the position and size of the last region you shared (four numbers), so the next time it starts from the same rectangle. On macOS it is in the standard preferences; on Windows, in the text file `%APPDATA%\Mirilla\last-region`.
- **No input monitoring.** It only receives mouse and keyboard events for its own windows (the selection, the floating menu and the drawing layer), like any app.

## Permissions

| Permission | Why |
|---|---|
| Screen & System Audio Recording (macOS) | To capture the region you share. Mirilla does not capture audio. |

Windows asks for no permission to capture the screen. Mirilla hides its own windows (border, menu, editor) from every screen capture on Windows, not only its own, so they also stay out of a full-screen share in your call app.

## Verifying it

Mirilla is open source: everything above can be checked in the code. Screen capture lives in [`crates/app/src/platform/macos`](crates/app/src/platform/macos) and [`crates/app/src/platform/windows`](crates/app/src/platform/windows), and the app has no networking dependencies (see [`Cargo.lock`](Cargo.lock)).

If you find anything that contradicts this document, please report it as described in [SECURITY.md](SECURITY.md).
