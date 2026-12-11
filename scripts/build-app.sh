#!/bin/sh
# Build and sign the Mirilla app, universal (Apple Silicon and Intel). Nothing is sent to Apple.
#
#   scripts/build-app.sh            "Mirilla Dev.app": to try your changes as a real app
#   scripts/build-app.sh release    "Mirilla.app": the app that gets published
#
# Output: target/dist/<name>.app
#
# The two are different apps for macOS (different name and bundle identifier), so they can
# be installed side by side and each keeps its own screen recording permission. That
# matters because macOS ties the permission to the bundle identifier *and* the signature:
# a locally built "Mirilla" would clash with a downloaded one signed by someone else.
#
# Signing: $MIRILLA_SIGN_IDENTITY if set, otherwise the first "Developer ID Application"
# certificate in your keychain, then (dev only) the first "Apple Development" one, then ad
# hoc. Keep using the same certificate: macOS stops honouring the permission when the
# signer changes, and an ad-hoc signature changes on every build.
#
# To publish a version, use scripts/build-release-installer.sh.
set -eu

VARIANT=${1:-dev}
case "$VARIANT" in
dev)
    APP_NAME="Mirilla Dev"
    BUNDLE_ID=io.github.omorest.mirilla.dev
    ;;
release)
    APP_NAME=Mirilla
    BUNDLE_ID=io.github.omorest.mirilla
    ;;
*)
    echo "usage: $0 [dev|release]" >&2
    exit 2
    ;;
esac
MIN_MACOS=14.0

if [ "$(uname)" != Darwin ]; then
    echo "error: this script only runs on macOS" >&2
    exit 1
fi

cd "$(dirname "$0")/.."

ICONS=crates/app/assets/icon
TARGET=${CARGO_TARGET_DIR:-target}
APP="$TARGET/dist/$APP_NAME.app"
# `cargo pkgid` prints `…#mirilla@0.1.0` (or `…#0.1.0`): keep what follows the last # or @.
VERSION=$(cargo pkgid -p mirilla | sed 's/.*[#@]//')

# Without this deployment target the Intel binary can't find the Swift runtime that
# screencapturekit needs and stops at launch.
export MACOSX_DEPLOYMENT_TARGET=$MIN_MACOS

echo "==> Building mirilla $VERSION ($VARIANT) for Apple Silicon and Intel"
ARCHES="aarch64-apple-darwin x86_64-apple-darwin"
BINARIES=
for ARCH in $ARCHES; do
    cargo build --release -p mirilla --target "$ARCH"
    BINARIES="$BINARIES $TARGET/$ARCH/release/mirilla"
done

echo "==> Assembling $APP"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
# shellcheck disable=SC2086 # one path per architecture
lipo -create -output "$APP/Contents/MacOS/mirilla" $BINARIES
# Fixed icon, used by macOS 14 and 15 (and as a fallback).
cp "$ICONS/Mirilla.icns" "$APP/Contents/Resources/Mirilla.icns"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>$APP_NAME</string>
    <key>CFBundleDisplayName</key>
    <string>$APP_NAME</string>
    <key>CFBundleExecutable</key>
    <string>mirilla</string>
    <key>CFBundleIdentifier</key>
    <string>$BUNDLE_ID</string>
    <key>CFBundleVersion</key>
    <string>$VERSION</string>
    <key>CFBundleShortVersionString</key>
    <string>$VERSION</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleIconFile</key>
    <string>Mirilla</string>
    <key>CFBundleIconName</key>
    <string>Mirilla</string>
    <key>LSMinimumSystemVersion</key>
    <string>$MIN_MACOS</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

# Light/dark icon for macOS 26+, compiled from the Icon Composer file. Needs Xcode 26 or
# later; without it the app simply keeps the fixed icon above.
ICON_TMP=$(mktemp -d)
if xcrun actool "$ICONS/Mirilla.icon" --compile "$ICON_TMP" --app-icon Mirilla \
    --enable-on-demand-resources NO --development-region en \
    --target-device mac --platform macosx --minimum-deployment-target "$MIN_MACOS" \
    --output-partial-info-plist "$ICON_TMP/partial.plist" >/dev/null 2>&1 \
    && [ -f "$ICON_TMP/Assets.car" ]; then
    cp "$ICON_TMP/Assets.car" "$APP/Contents/Resources/Assets.car"
else
    echo "note: no light/dark icon (needs Xcode 26+); using the fixed icon"
fi
rm -rf "$ICON_TMP"

# First certificate in the keychain whose name starts with "$1" (its SHA-1 hash).
find_identity() {
    security find-identity -v -p codesigning 2>/dev/null \
        | sed -n "s/^ *[0-9]*) \\([0-9A-F]*\\) \"$1.*/\\1/p" | head -n 1
}

IDENTITY=${MIRILLA_SIGN_IDENTITY:-}
[ -n "$IDENTITY" ] || IDENTITY=$(find_identity "Developer ID Application")
if [ "$VARIANT" = release ]; then
    if [ -z "$IDENTITY" ]; then
        echo "error: the release app needs a \"Developer ID Application\" certificate" \
            "in the keychain" >&2
        exit 1
    fi
else
    [ -n "$IDENTITY" ] || IDENTITY=$(find_identity "Apple Development")
    if [ -z "$IDENTITY" ]; then
        IDENTITY=-
        echo "warning: no signing certificate found, signing ad hoc;" \
            "macOS will ask for the screen recording permission again after every build" >&2
    fi
fi

echo "==> Signing"
# Hardened runtime always, so the dev app behaves like the published one. The release app
# also asks for Apple's secure timestamp (needs network), which notarization requires.
if [ "$VARIANT" = release ]; then
    codesign --force --options runtime --timestamp --sign "$IDENTITY" "$APP"
else
    codesign --force --options runtime --sign "$IDENTITY" "$APP"
fi
codesign --verify --strict "$APP"
# Finder may have cached the icon while the bundle was half-built; make it look again.
touch "$APP"

echo
echo "App: $APP"
