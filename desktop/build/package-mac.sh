#!/usr/bin/env bash
# Build Superior.app, sign it with Developer ID (hardened runtime), notarize
# and staple it, then make the release .zip (for in-app updates) and .dmg.
# Signing runs when MAC_SIGN_IDENTITY is set; notarization also needs
# APPLE_ID, APPLE_APP_SPECIFIC_PASSWORD and APPLE_TEAM_ID.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
ARCH=$(uname -m)
[ "$ARCH" = "x86_64" ] && ARCH=x64
APP=dist/Superior.app
ZIP="dist/Superior-$VERSION-$ARCH-mac.zip"
DMG="dist/Superior-$VERSION-$ARCH.dmg"

rm -rf dist
cargo packager --release --formats app

notarize() {
  if [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_APP_SPECIFIC_PASSWORD:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ]; then
    xcrun notarytool submit "$1" --apple-id "$APPLE_ID" --password "$APPLE_APP_SPECIFIC_PASSWORD" --team-id "$APPLE_TEAM_ID" --wait
    return 0
  fi
  echo "Notarization skipped: APPLE_* credentials are not set."
  return 1
}

if [ -n "${MAC_SIGN_IDENTITY:-}" ]; then
  codesign --force --deep --options runtime --timestamp --sign "$MAC_SIGN_IDENTITY" "$APP"
  codesign --verify --deep --strict --verbose=2 "$APP"
  ditto -c -k --sequesterRsrc --keepParent "$APP" "$ZIP"
  if notarize "$ZIP"; then
    xcrun stapler staple "$APP"
  fi
else
  echo "Signing skipped: MAC_SIGN_IDENTITY is not set (in-app updates need a signed app)."
fi

# The update zip holds the (stapled) app at its root, as Squirrel.Mac expects.
rm -f "$ZIP"
ditto -c -k --sequesterRsrc --keepParent "$APP" "$ZIP"

STAGE=$(mktemp -d)
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "Superior" -srcfolder "$STAGE" -ov -format UDZO "$DMG"
rm -rf "$STAGE"
if [ -n "${MAC_SIGN_IDENTITY:-}" ]; then
  codesign --force --timestamp --sign "$MAC_SIGN_IDENTITY" "$DMG"
  if notarize "$DMG"; then
    xcrun stapler staple "$DMG"
  fi
fi
ls -la dist
