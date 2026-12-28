#!/usr/bin/env bash
set -euo pipefail

# Override Windows-GNU rust-toolchain.toml automatically on macOS hosts
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-stable}"

# Packages NyanTouch into a Universal (Apple Silicon + Intel) macOS .app bundle and .dmg installer.
# Usage (on macOS):
#   ./scripts/package_macos.sh          # Universal (arm64 + x86_64)
#   ./scripts/package_macos.sh --native # Native host arch only (faster local dev build)

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
DIST_DIR="$ROOT_DIR/target/macos-dist"
APP_DIR="$DIST_DIR/NyanTouch.app"
DMG_PATH="$DIST_DIR/NyanTouch-macOS-Universal.dmg"

rm -rf "$DIST_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

if [[ "${1:-}" == "--native" ]]; then
  echo "==> Building native macOS release binary..."
  cargo build --release --manifest-path "$ROOT_DIR/Cargo.toml"
  cp "$ROOT_DIR/target/release/NyanTouch" "$APP_DIR/Contents/MacOS/NyanTouch"
  DMG_PATH="$DIST_DIR/NyanTouch-macOS.dmg"
else
  echo "==> Building Apple Silicon (aarch64-apple-darwin) + Intel (x86_64-apple-darwin)..."
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  cargo build --release --target aarch64-apple-darwin --manifest-path "$ROOT_DIR/Cargo.toml"
  cargo build --release --target x86_64-apple-darwin --manifest-path "$ROOT_DIR/Cargo.toml"
  lipo -create \
    "$ROOT_DIR/target/aarch64-apple-darwin/release/NyanTouch" \
    "$ROOT_DIR/target/x86_64-apple-darwin/release/NyanTouch" \
    -output "$APP_DIR/Contents/MacOS/NyanTouch"
fi
chmod +x "$APP_DIR/Contents/MacOS/NyanTouch"

echo "==> Generating NyanTouch.icns from assets/nyantouch_icon.png..."
ICONSET="$DIST_DIR/NyanTouch.iconset"
mkdir -p "$ICONSET"
SRC_PNG="$ROOT_DIR/assets/nyantouch_icon.png"
for sz in 16 32 128 256; do
  sips -z $sz $sz "$SRC_PNG" --out "$ICONSET/icon_${sz}x${sz}.png" >/dev/null
  sz2=$((sz * 2))
  sips -z $sz2 $sz2 "$SRC_PNG" --out "$ICONSET/icon_${sz}x${sz}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP_DIR/Contents/Resources/NyanTouch.icns"
rm -rf "$ICONSET"

cat > "$APP_DIR/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>にゃんタッチ (NyanTouch)</string>
  <key>CFBundleExecutable</key>
  <string>NyanTouch</string>
  <key>CFBundleIconFile</key>
  <string>NyanTouch</string>
  <key>CFBundleIdentifier</key>
  <string>com.kaierhyeh.nyantouch</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>NyanTouch</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>0.3.0</string>
  <key>CFBundleVersion</key>
  <string>0.3.0</string>
  <key>LSMinimumSystemVersion</key>
  <string>11.0</string>
  <key>LSUIElement</key>
  <true/>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key>
  <true/>
</dict>
</plist>
PLIST

echo "==> Ad-hoc code signing NyanTouch.app..."
codesign --force --deep --sign - "$APP_DIR"

echo "==> Creating drag-to-Applications DMG at $DMG_PATH..."
STAGING="$DIST_DIR/dmg-stage"
mkdir -p "$STAGING"
cp -R "$APP_DIR" "$STAGING/"
ln -s /Applications "$STAGING/Applications"
hdiutil create -volname "NyanTouch" -srcfolder "$STAGING" -ov -format UDZO "$DMG_PATH" >/dev/null
rm -rf "$STAGING"

echo "==> Done! Packaged: $DMG_PATH"
