# Shortcuts for the commands in README.md and CONTRIBUTING.md. Run `make` to list them.

.DEFAULT_GOAL := help
.PHONY: help run test format lint check check-capture render-ui-preview build-dev-app build-release-installer clean

help: ## List the available commands
	@awk -F ':.*## ' '/^[a-z-]+:.*## / { printf "  make %-24s %s\n", $$1, $$2 }' $(MAKEFILE_LIST)

run: ## Run Mirilla from source
	cargo run --release

test: ## Run all tests
	cargo test --workspace

format: ## Format the code
	cargo fmt --all

lint: ## Check formatting and run clippy, as CI does
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets -- -D warnings

check: lint test ## Everything to run before opening a pull request

check-capture: ## macOS only: check that screen capture works, without any UI
	cargo run -p mirilla-platform-macos --example probe

render-ui-preview: ## Draw the UI to target/ui-preview.png
	cargo run -p mirilla-core --example preview -- target/ui-preview.png

build-dev-app: ## macOS only: build "Mirilla Dev.app" to try your changes as a real app
	scripts/build-app.sh dev

build-release-installer: ## macOS only: build the .dmg to publish (signed; uploads it to Apple to notarize)
	scripts/build-release-installer.sh

clean: ## Remove build output
	cargo clean
