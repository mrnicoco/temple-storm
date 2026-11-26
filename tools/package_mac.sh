#!/bin/bash
# Phase 12: packages the native viewer as a macOS app (Apple silicon), ad-hoc signed, zipped for download.
# Usage: tools/package_mac.sh [ASSETS_DIR] [OUT_DIR]
set -euo pipefail
REPO="$(cd "$(dirname "$0")/.." && pwd)"
ASSETS="${1:-$HOME/blender_bake_demo/temple_storm/v12_native_metal}"
OUT="${2:-$REPO/native/dist}"
APP="$OUT/Temple of the Storm.app"
VERSION="$(grep -m1 '^version' "$REPO/native/Cargo.toml" | cut -d'"' -f2)"
export PATH="$HOME/.cargo/bin:$PATH"

cd "$REPO/native" && cargo build --release
LIB="$(ls -t $(find target/release/build -path "*temple_native*" -name scene.metallib) | head -1)"

rm -rf "$APP" && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/assets"
cp target/release/temple_native "$APP/Contents/MacOS/"
cp "$LIB" "$APP/Contents/Resources/assets/scene.metallib"
# only what the viewer reads (scene/build outputs of the version folder)
for f in storm_ruins_raw.glb boulders_frac_raw.glb lightmaps.json rain_occ.json rain_occ.png drips.json occ3d.png fire_flipbook.png \
         granite_color.jpg granite_rh.jpg weather.jpg limestone_color.jpg limestone_rh.jpg grass_color.jpg grass_rh.jpg \
         dirt_color.jpg dirt_rh.jpg scree_color.jpg scree_rh.jpg rock_color.jpg rock_rh.jpg ground_splat.png ground_hollow.png \
         lm_temple_moon.jpg lm_temple_sky.jpg lm_temple_brazierL.jpg lm_temple_brazierR.jpg lm_terrain_cool.jpg lm_terrain_braziers.jpg; do
  cp "$ASSETS/$f" "$APP/Contents/Resources/assets/"
done
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Temple of the Storm</string>
  <key>CFBundleDisplayName</key><string>Temple of the Storm</string>
  <key>CFBundleIdentifier</key><string>dev.mrnicoco.temple-storm</string>
  <key>CFBundleExecutable</key><string>temple_native</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>12.0</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSArchitecturePriority</key><array><string>arm64</string></array>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
EOF
codesign --force --deep --sign - "$APP"          # ad-hoc: first launch needs right-click > Open
codesign --verify --deep --strict "$APP"
ZIP="$OUT/TempleOfTheStorm-macOS-arm64-v12.zip"
rm -f "$ZIP" && (cd "$OUT" && ditto -c -k --sequesterRsrc --keepParent "Temple of the Storm.app" "$(basename "$ZIP")")
shasum -a 256 "$ZIP" | tee "$ZIP.sha256"
du -sh "$APP" "$ZIP"
