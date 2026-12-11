<p align="center">
  <img src="crates/app/assets/icon/icon-light.svg" width="128" height="128" alt="Mirilla icon">
</p>

<h1 align="center">Mirilla - Share part of your screen</h1>

<p align="center">
  <a href="https://github.com/omorest/mirilla/actions/workflows/ci.yml"><img src="https://github.com/omorest/mirilla/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg" alt="License: GPL v3+"></a>
</p>

Share just a region of your screen in any video call app (Google Meet, Microsoft Teams, Zoom, Slack…). Native, fast and open source.

*Mirilla* (pronounced *mee-REE-yah*) is Spanish for the peephole in a door: you only see a small part of what's on the other side.

<p align="center">
  <img src="docs/assets/demo.gif" alt="Mirilla in a Google Meet call: picking a region of the screen, sharing it, drawing over it, then moving and resizing it while the call follows" width="100%">
</p>

## Install

### macOS

Mirilla runs on **macOS 14 or later**, on Macs with **Apple Silicon**.

1. Download the latest `.dmg` from the [releases page](https://github.com/omorest/mirilla/releases/latest).
2. Open it and drag **Mirilla** to **Applications**.
3. Open Mirilla. The first time, macOS asks for the screen recording permission: turn Mirilla on in **System Settings → Privacy & Security → Screen & System Audio Recording**, then open it again.

### Windows (experimental)

Mirilla runs on **Windows 10 (version 2004) or later** and **Windows 11**, 64-bit.

1. Download `Mirilla-<version>-windows-x64.zip` from the [releases page](https://github.com/omorest/mirilla/releases/latest) and extract it.
2. Open **Mirilla.exe**. There is nothing to install and no permission to grant.

The Windows app isn't code-signed, so the first time you open it **Windows SmartScreen** shows "Windows protected your PC". Click **More info**, then **Run anyway**. Windows remembers the choice for that file.

## How to use it

1. **Pick a region.** When Mirilla starts, your screen freezes and dims, and a rectangle appears (the last region you used, if any):
   - drag inside it to **move** it,
   - drag its edges or corners to **resize** it,
   - drag outside it to **draw a new one**,
   - press **✓** (or `Enter`) to start sharing. `Esc` cancels.
2. **In your call,** share the window called **"Mirilla — share this window"**. You won't see that window on your screen (it sits just off its edge), but Meet, Teams and Zoom list it like any other.
3. **While you share,** a violet border marks the region, and a floating **`⋯` menu** sits next to its top-right corner:

   | Tool | What it does |
   |---|---|
   | ✏️ Draw | Draw over the region. **Everyone in the call sees it.** `⌘Z` (`Ctrl+Z` on Windows) undoes. |
   | ⏱ / 📌 Fading / Fixed | Strokes fade out after 10 seconds, or stay until you clear them. |
   | 🗑 Clear | Erase all drawings. |
   | ✥ Move | Drag the region somewhere else. |
   | ⤢ Resize | Drag its edges or corners. |
   | ✕ Stop | Stop sharing and quit. |

   Click a tool again, or press `Enter` / `Esc`, to leave it. Changes apply live: **the call is never interrupted**.

## Privacy

Mirilla has no network access and no telemetry, and never saves what it captures: the only things it writes to disk are small preferences (on macOS, whether it has asked for the permission; on both systems, where your last region was). Details in [PRIVACY.md](PRIVACY.md).

## Building from source

You need [Rust](https://rustup.rs) and a Mac with macOS 14 or later, or Windows 10 (2004) or later.

```sh
make run
```

On Windows without `make`, use `cargo run --release`.

Run `make` to see the other commands. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to work on Mirilla, and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) how it is built and why it is fast.

## Roadmap

- [x] Move or resize the region live from the floating menu
- [x] Draw over the region (visible in the call), with undo, clear and fading strokes
- [x] App with its own icon and a signed, notarized installer
- [ ] Multiple monitors (currently the main display)
- [ ] Menu bar icon and global shortcut
- [ ] Keep notifications out of what you share
- [ ] Intel Macs
- [x] Windows (experimental)
- [ ] Linux
- [ ] Show options to share a part of the screen (left, right, top, bottom..)

## Contributing

Bug reports, ideas and pull requests are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). Mirilla is a personal project maintained in spare time. Changes are listed in the [CHANGELOG](CHANGELOG.md).

## License

Mirilla is free software: you can redistribute it and/or modify it under the terms of the **GNU General Public License v3.0 or later** ([`LICENSE`](LICENSE)). Any distributed version, modified or not, must also be published with its source code under the same license.

Icons are from [Lucide](https://lucide.dev), licensed under ISC ([`crates/core/assets/icons/LICENSE-lucide.txt`](crates/core/assets/icons/LICENSE-lucide.txt)).
