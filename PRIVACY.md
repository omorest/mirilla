# Privacy

Mirilla records your screen, so here is exactly what it does with it.

## What Mirilla does

- Captures **only the region you select**, and only **while you are sharing**. Before you confirm a region, it takes a single screenshot of the display to show the selection overlay; that image stays in memory.
- Shows the captured region in its own window ("Mirilla — share this window"). Your video-call app is what sends that window to other people, and only if you choose to share it there.
- Keeps everything **in memory**. When you stop sharing, it's gone.

## What Mirilla does not do

- **No network access.** Mirilla never connects to the internet: no servers, no accounts, no update checks.
- **No telemetry, analytics or crash reporting.**
- **Nothing is written to disk**: no recordings, screenshots, logs or settings files.
- **No input monitoring.** It only receives mouse and keyboard events for its own windows (the selection, the floating menu and the drawing layer), like any app.

## Permissions

| Permission | Why |
|---|---|
| Screen & System Audio Recording (macOS) | To capture the region you share. Mirilla does not capture audio. |

## Verifying it

Mirilla is open source: everything above can be checked in the code. Screen capture lives in [`crates/platform-macos`](crates/platform-macos), and the app has no networking dependencies (see [`Cargo.lock`](Cargo.lock)).

If you find anything that contradicts this document, please report it as described in [SECURITY.md](SECURITY.md).
