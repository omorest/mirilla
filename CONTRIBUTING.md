# Contributing to Mirilla

Thanks for your interest! Mirilla is a personal project maintained in spare time, so replies may take a few days.

## Before you start

- **Bugs:** open an issue using the bug template, including your OS version, chip (Apple Silicon or Intel), call app and number of monitors.
- **Features and larger changes:** open an issue (or a discussion) first, so we can agree on the approach before you spend time on it. Mirilla tries to stay small and focused, so not every idea will fit.
- Issues labelled `good first issue` are a good entry point; `help wanted` ones are welcome contributions.

## Building

Requirements: the Rust toolchain pinned in [`rust-toolchain.toml`](rust-toolchain.toml) (installed automatically by [rustup](https://rustup.rs)) and, on macOS, macOS 14 or later.

```sh
cargo run --release                                     # run the app
cargo test --workspace                                  # all tests
cargo run -p mirilla-platform-macos --example probe     # check capture without UI
cargo run -p mirilla-core --example preview -- out.png  # render the UI to a PNG
```

The first run asks for screen recording permission for your terminal or editor; see the [README](README.md#running-macos-14).

## Project layout

```
crates/core/            shared logic, no OS dependencies (geometry, selection, menu, drawing, rendering)
crates/platform-macos/  ScreenCaptureKit backend implementing mirilla_core::ScreenCapturer
crates/app/             the binary: windows and event loop (winit + softbuffer)
crates/app/src/platform the only place that knows which OS it runs on
```

The main rule: **`core` never depends on anything OS-specific.** Logic that can be tested without a window (geometry, hit-testing, state machines, rendering into buffers) belongs in `core`, with tests. See [Adding Windows or Linux](README.md#adding-windows-or-linux) to port Mirilla to another OS.

## Pull requests

1. Fork the repository and create a branch (`feat/snap-to-window`, `fix/menu-offscreen`…).
2. Keep PRs focused: one change per PR is easier to review.
3. Before pushing, make sure these pass. CI runs them on Linux, which doesn't build the macOS-specific code, so run them on a Mac if you touched it:

   ```sh
   cargo fmt --all
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```

4. Add tests for new logic in `core`, and update the [CHANGELOG](CHANGELOG.md) under **Unreleased** if users will notice the change.
5. For UI changes, include a screenshot or short recording in the PR.

PRs are squash-merged, so the PR title becomes the commit message on `main`.

### Commit messages

Use [Conventional Commits](https://www.conventionalcommits.org/); the changelog is generated from them with [git-cliff](https://git-cliff.org):

```
feat: snap the region to a window
fix(toolbar): keep the menu inside the screen on secondary displays
docs: explain the output window in the README
```

Common types: `feat` (new feature), `fix` (bug fix), `perf`, `refactor`, `docs`, `test`, `ci`, `chore`. Add `!` (`feat!:`) for breaking changes.

## Code style

- Everything in the repository (code, comments, docs, commit messages) is in English.
- Formatting is `rustfmt`'s default; Clippy warnings are errors in CI.
- Comments explain *why*, not *what*. Every `unsafe` block gets a `// SAFETY:` comment.

## License

Mirilla is licensed under [GPL-3.0-or-later](LICENSE). By contributing, you agree that your contributions are licensed under the same terms. You keep the copyright of your work.

## Code of conduct

This project follows the [Contributor Covenant](CODE_OF_CONDUCT.md). Be kind.
