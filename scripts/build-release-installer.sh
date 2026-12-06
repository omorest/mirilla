#!/bin/sh
# Build the installer to publish: a .dmg with Mirilla.app that anyone can download and
# open with a double click (signed with your Developer ID, notarized by Apple, stapled).
#
#   scripts/build-release-installer.sh
#
# Output: target/Mirilla-<version>.dmg
#
# This uploads the .dmg to Apple's notary service and waits for the verdict (usually a few
# minutes). To try your changes locally use scripts/build-app.sh, which sends nothing.
#
# One-time setup:
#   1. A "Developer ID Application" certificate in your keychain (developer.apple.com →
#      Certificates; only the Account Holder can create it).
#   2. Notary credentials stored in the keychain under the profile name "mirilla-notary"
#      (override with $MIRILLA_NOTARY_PROFILE):
#        xcrun notarytool store-credentials mirilla-notary --apple-id <you> --team-id <team>
#      It asks for an app-specific password from account.apple.com.
set -eu

if [ "$(uname)" != Darwin ]; then
    echo "error: this script only runs on macOS" >&2
    exit 1
fi

cd "$(dirname "$0")/.."

PROFILE=${MIRILLA_NOTARY_PROFILE:-mirilla-notary}
TARGET=${CARGO_TARGET_DIR:-target}
APP=$TARGET/dist/Mirilla.app
STAGING=$TARGET/installer-staging
VERSION=$(cargo pkgid -p mirilla | sed 's/.*[#@]//')
DMG=$TARGET/Mirilla-$VERSION.dmg

# Fail before the slow part if the notary credentials are missing.
if ! xcrun notarytool history --keychain-profile "$PROFILE" >/dev/null 2>&1; then
    echo "error: no usable notary credentials under the keychain profile \"$PROFILE\"" >&2
    echo "       (see the setup notes at the top of this script)" >&2
    exit 1
fi

scripts/build-app.sh release

# Sign the installer with the same certificate as the app, which must be a Developer ID.
SIGNER=$(codesign -dvv "$APP" 2>&1 | sed -n 's/^Authority=\(Developer ID Application.*\)/\1/p' | head -n 1)
if [ -z "$SIGNER" ]; then
    echo "error: $APP is not signed with a Developer ID Application certificate" >&2
    exit 1
fi

echo "==> Creating $DMG"
rm -rf "$STAGING" "$DMG"
mkdir -p "$STAGING"
ditto "$APP" "$STAGING/Mirilla.app"
# The link lets people drag Mirilla onto Applications from the mounted image.
ln -s /Applications "$STAGING/Applications"
hdiutil create -volname Mirilla -srcfolder "$STAGING" -ov -format UDZO "$DMG" >/dev/null
rm -rf "$STAGING"
codesign --force --timestamp --sign "$SIGNER" "$DMG"

echo "==> Notarizing (this uploads the installer to Apple and waits)"
LOG=$(mktemp)
trap 'rm -f "$LOG"' EXIT
xcrun notarytool submit "$DMG" --keychain-profile "$PROFILE" --wait 2>&1 | tee "$LOG"
# notarytool can exit 0 for a rejected upload, so check the verdict itself.
if ! grep -q "status: Accepted" "$LOG"; then
    ID=$(sed -n 's/^ *id: //p' "$LOG" | head -n 1)
    echo "error: Apple did not accept the upload. Details:" >&2
    echo "       xcrun notarytool log $ID --keychain-profile $PROFILE" >&2
    exit 1
fi

echo "==> Stapling the ticket"
xcrun stapler staple "$DMG"

echo "==> Checking what Gatekeeper will say"
spctl --assess --type open --context context:primary-signature --verbose=2 "$DMG"
spctl --assess --type execute --verbose=2 "$APP"

echo
echo "Ready to publish: $DMG"
