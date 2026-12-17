#!/usr/bin/env bash
# Builds a universal (Apple silicon + Intel) DMonitor.app and DMonitor-macos.zip.
# Needs: rustup targets aarch64-apple-darwin and x86_64-apple-darwin, Xcode command line tools.
# The app is ad-hoc signed (no Apple Developer ID), so the first start needs right-click → Open.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=11.0
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
for t in aarch64-apple-darwin x86_64-apple-darwin; do
  cargo build --release --locked --target "$t"
done
rm -rf dist && mkdir -p dist
app="dist/DMonitor.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/dmonitor" \
  target/aarch64-apple-darwin/release/dmonitor target/x86_64-apple-darwin/release/dmonitor

# Icon: the same procedural logo as on Windows, rendered at every size iconutil wants.
"$app/Contents/MacOS/dmonitor" --export-logo dist/logo >/dev/null
iconset="dist/dmonitor.iconset"
mkdir -p "$iconset"
for s in 16 32 128 256 512; do
  cp "dist/logo/dmonitor_${s}.png" "$iconset/icon_${s}x${s}.png"
  d=$((s * 2))
  cp "dist/logo/dmonitor_${d}.png" "$iconset/icon_${s}x${s}@2x.png"
done
iconutil -c icns -o "$app/Contents/Resources/dmonitor.icns" "$iconset"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>DMonitor</string>
  <key>CFBundleDisplayName</key><string>DMonitor</string>
  <key>CFBundleIdentifier</key><string>io.github.tothdavid201.dmonitor</string>
  <key>CFBundleExecutable</key><string>dmonitor</string>
  <key>CFBundleIconFile</key><string>dmonitor</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleVersion</key><string>${version}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# Licenses go inside the bundle before signing, so the signature covers them.
cp LICENSE "$app/Contents/Resources/LICENSE.txt"
cp licenses/THIRD_PARTY_LICENSES-macos.txt "$app/Contents/Resources/THIRD_PARTY_LICENSES.txt"
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"
ditto -c -k --keepParent "$app" dist/DMonitor-macos.zip
echo dist/DMonitor-macos.zip
