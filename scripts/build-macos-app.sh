#!/usr/bin/env bash
# Builds "TOTP Reader.app" for macOS, plus a .tar.gz of it ready to share or attach to a release.
#
#   scripts/build-macos-app.sh
#
# Output: target/macos/TOTP Reader.app
#         target/macos/totp-reader-macos-<arm64|x86_64>.tar.gz
set -euo pipefail

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "This script builds a macOS app bundle and must run on macOS." >&2
  exit 1
fi

cd "$(dirname "$0")/.."

APP_NAME="TOTP Reader"
BIN_NAME="totp-reader"
BUNDLE_ID="io.github.ihsanberahim.totp-reader"
VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n 1)"
ARCH="$(uname -m)"
OUT_DIR="target/macos"
APP="$OUT_DIR/$APP_NAME.app"

cargo build --release

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "target/release/$BIN_NAME" "$APP/Contents/MacOS/$BIN_NAME"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleExecutable</key>
  <string>$BIN_NAME</string>
  <key>CFBundleIdentifier</key>
  <string>$BUNDLE_ID</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>$APP_NAME</string>
  <key>CFBundleDisplayName</key>
  <string>$APP_NAME</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>$VERSION</string>
  <key>CFBundleVersion</key>
  <string>$VERSION</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.utilities</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <!-- The GUI renders with OpenGL: without this, dual-GPU Macs switch to the discrete GPU. -->
  <key>NSSupportsAutomaticGraphicsSwitching</key>
  <true/>
</dict>
</plist>
PLIST

# Ad-hoc signature: enough for the app to run on the Mac that built it (Apple Silicon
# refuses unsigned code). It is not a Developer ID signature, so a copy downloaded on
# another Mac must be approved once in Gatekeeper (see README).
codesign --force --sign - "$APP"

TARBALL="$OUT_DIR/$BIN_NAME-macos-$ARCH.tar.gz"
tar -C "$OUT_DIR" -czf "$TARBALL" "$APP_NAME.app"

echo "Built: $APP"
echo "Archive: $TARBALL"
echo "Open it with: open \"$APP\""
