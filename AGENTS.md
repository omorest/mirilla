# Guide for AI coding agents

Mirilla is a macOS app, written in Rust, that shares just a region of the screen in any video call. Read [CONTRIBUTING.md](CONTRIBUTING.md) for the workflow and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for how the code is organised; this file only adds what an agent tends to get wrong.

## Commands

Use `make`, not raw `cargo` commands. `make` on its own lists everything.

| Command | Use it to |
|---|---|
| `make check` | Check formatting, run Clippy and the tests. Run it before saying a change is done. |
| `make format` | Fix formatting. |
| `make run` | Run the app from source. It takes over the screen, so ask before running it. |
| `make build-dev-app` | Build "Mirilla Dev.app" so a person can try the change as a real app. |

Never run `make build-release-installer` (or `scripts/build-release-installer.sh`) unless you are explicitly asked to: it uploads the app to Apple for notarization.

## Rules of the codebase

- **`crates/core` has no operating-system dependencies.** Anything OS-specific goes in `crates/app/src/platform/`, the only place that knows which OS it runs on; all macOS code is in `platform/macos/` and all Windows code in `platform/windows/`. A function added to `platform/macos/mod.rs` also needs its counterpart in `platform/windows/mod.rs` and `platform/unsupported.rs`.
- **`unsafe` is only allowed in `crates/app/src/platform/macos/` and `crates/app/src/platform/windows/`.** The rest of the app denies it and `core` forbids it.
- Logic that can be tested without a window belongs in `core`, with tests.
- Every `unsafe` block gets a `// SAFETY:` comment. Comments explain *why*, not *what*.
- Everything in the repository is in English: code, comments, docs and commit messages.
- Avoid new dependencies when a few lines of code will do.

## Verifying a change

- CI compiles and tests on Linux, macOS and Windows, but it can't open windows or record the screen. Run `make check` on a Mac before pushing; for Windows changes, also try the app on a Windows PC.
- Tests don't cover windows, dialogs or screen capture. If a change affects what the user sees, say plainly that it needs to be tried by hand; don't report it as verified.
- Try changes with **Mirilla Dev** (`make build-dev-app`), never with a locally built "Mirilla". macOS ties the screen recording permission to the bundle identifier and the code signature, so changing either makes the permission stop working while still showing as granted. Don't change the bundle identifiers or the signing rules in `scripts/build-app.sh`.

## Commits and pull requests

- Commit messages and pull request titles follow [Conventional Commits](https://www.conventionalcommits.org/) (`feat: …`, `fix(toolbar): …`). A git hook and CI both check it; the rule is in `scripts/check-commit-message.sh`.
- Don't add co-author trailers for AI tools to commits, or "generated with" footers to commits or pull requests.
- Work on a branch and open a pull request; never push to `main`. Pull requests are squash-merged, so the title becomes the commit.
- If users will notice the change, add a line to [CHANGELOG.md](CHANGELOG.md) under **Unreleased**.
- If a change affects what Mirilla stores or sends, update [PRIVACY.md](PRIVACY.md) in the same pull request: it must stay exactly true.
- Fill in the pull request template honestly, including what was not tested.

## Comments

About the comments only write just the necessary.