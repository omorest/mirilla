# Contributing to Mirilla

Thanks for your interest! Mirilla is a personal project maintained in spare time, so replies may take a few days.

## Before you start

- **Bugs:** open an issue using the bug template, including your OS version, chip (Apple Silicon or Intel), call app and number of monitors.
- **Features and larger changes:** open an issue (or a discussion) first, so we can agree on the approach before you spend time on it. Mirilla tries to stay small and focused, so not every idea will fit.
- Issues labelled `good first issue` are a good entry point; `help wanted` ones are welcome contributions.

## Getting started

You need a Mac with macOS 14 or later and [rustup](https://rustup.rs); the Rust version pinned in [`rust-toolchain.toml`](rust-toolchain.toml) installs itself on the first build.

Everything is done through `make`. Run `make` on its own to list the commands:

| Command | What it does |
|---|---|
| `make setup` | Turn on the git hooks that check commit messages. Any other `make` command does it too. |
| `make run` | Run Mirilla from source. |
| `make test` | Run all tests. |
| `make format` | Format the code. |
| `make lint` | Check formatting and run Clippy, as CI does. |
| `make check` | `lint` and `test`: run it before opening a pull request. |
| `make check-capture` | Check that screen capture works, without any UI. |
| `make render-ui-preview` | Draw the UI (menu, selection, a sample drawing) to `target/ui-preview.png`. |
| `make build-dev-app` | Build "Mirilla Dev.app", to try your changes as a real app. |

On Windows you need the MSVC build tools (they come with Visual Studio or its Build Tools). `make` isn't there by default, so use the `cargo` command behind each target in the [Makefile](Makefile), for example `cargo run --release`.

The first time you use `make run`, macOS asks for the screen recording permission for the app you ran it from (Terminal, iTerm, VS Code…): turn that app on in **System Settings → Privacy & Security → Screen & System Audio Recording** and restart it.

### Trying your changes as a real app

`make build-dev-app` creates `target/dist/Mirilla Dev.app`. Open it like any app: it has its own icon and asks for the permission under its own name, not your terminal's. It is a separate app from the published "Mirilla", so you can keep both installed.

It is signed with a certificate from your keychain if you have one. Without one it still works, but macOS asks for the permission again after every build.

## How the code is organised

```
crates/core/                     what Mirilla does: selection, menu, drawing, the app's flow. No OS, no windows
crates/app/                      the windows and the event loop (winit + softbuffer)
crates/app/src/platform/         the only place that knows which OS it runs on
crates/app/src/platform/macos/   everything that talks to macOS (capture, dialogs, permission)
crates/app/src/platform/windows/ everything that talks to Windows (capture, dialogs, window tweaks)
```

The main rule: **`core` never depends on anything OS-specific.** Logic that can be tested without a window belongs in `core`, with tests.

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) has the details: each module, why Mirilla is fast, the debugging switches and how to port it to Windows or Linux.

## Pull requests

1. Fork the repository and create a branch (`feat/snap-to-window`, `fix/menu-offscreen`…).
2. Keep PRs focused: one change per PR is easier to review.
3. Before pushing, run `make check` (and `make format` if it complains about formatting). CI runs the same on Linux, macOS and Windows, but it can't open windows or record the screen, so try your change in the app too.
4. Add tests for new logic in `core`, and update the [CHANGELOG](CHANGELOG.md) under **Unreleased** if users will notice the change.
5. For UI changes, include a screenshot or short recording in the PR.

PRs are squash-merged, so the PR title becomes the commit message on `main`.

### Commit messages

Use [Conventional Commits](https://www.conventionalcommits.org/): `type: description` or `type(scope): description`. The changelog is generated from them with [git-cliff](https://git-cliff.org).

```
feat: snap the region to a window
fix(toolbar): keep the menu inside the screen on secondary displays
docs: explain the output window in the README
```

Types: `feat` (new feature), `fix` (bug fix), `perf`, `refactor`, `docs`, `test`, `ci`, `build`, `style`, `chore`. Add `!` (`feat!:`) for breaking changes.

This is checked in two places, with the same rule ([`scripts/check-commit-message.sh`](scripts/check-commit-message.sh)):

- **On your machine:** a git hook rejects a commit whose message doesn't follow the format. It is turned on the first time you run any `make` command (or `make setup`).
- **In CI:** every commit of a pull request and its title are checked. The title matters most, because it becomes the commit on `main`.

## Code style

- Everything in the repository (code, comments, docs, commit messages) is in English.
- Formatting is `rustfmt`'s default; Clippy warnings are errors in CI.
- Comments explain *why*, not *what*. Every `unsafe` block gets a `// SAFETY:` comment.

## License

Mirilla is licensed under [GPL-3.0-or-later](LICENSE). By contributing, you agree that your contributions are licensed under the same terms. You keep the copyright of your work.

## Code of conduct

This project follows the [Contributor Covenant](CODE_OF_CONDUCT.md). Be kind.
