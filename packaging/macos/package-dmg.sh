#!/usr/bin/env bash
set -euo pipefail

# Build a standard macOS ViewRS.app bundle and drag-to-Applications .dmg image.
# Usage: packaging/macos/package-dmg.sh <tag> <arch> <binary_path> <output_dir>
# Example: packaging/macos/package-dmg.sh v0.2.14 arm64 target/release/viewrs dist

TAG="${1:?tag required (e.g. v0.2.14)}"
ARCH="${2:?arch required (e.g. arm64)}"
BIN="${3:?binary path required}"
OUT_DIR="${4:?output dir required}"

VERSION="${TAG#v}"
APP_NAME="ViewRS"
APP_BUNDLE="${OUT_DIR}/${APP_NAME}.app"
DMG_NAME="ViewRS-${TAG}-macos-${ARCH}.dmg"
DMG_PATH="${OUT_DIR}/${DMG_NAME}"
ICONSET_DIR="${OUT_DIR}/ViewRS.iconset"
STAGE_DIR="${OUT_DIR}/dmg-stage"

rm -rf "${APP_BUNDLE}" "${ICONSET_DIR}" "${STAGE_DIR}" "${DMG_PATH}"
mkdir -p "${APP_BUNDLE}/Contents/MacOS" "${APP_BUNDLE}/Contents/Resources" "${ICONSET_DIR}" "${STAGE_DIR}"

cp "${BIN}" "${APP_BUNDLE}/Contents/MacOS/viewrs"
chmod +x "${APP_BUNDLE}/Contents/MacOS/viewrs"

# Generate multi-resolution .icns from assets/icon.png using native macOS tools
for size in 16 32 128 256 512; do
  sips -z "${size}" "${size}" "assets/icon.png" --out "${ICONSET_DIR}/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  if [ "${double}" -le 1024 ]; then
    sips -z "${double}" "${double}" "assets/icon.png" --out "${ICONSET_DIR}/icon_${size}x${size}@2x.png" >/dev/null
  fi
done
iconutil -c icns "${ICONSET_DIR}" -o "${APP_BUNDLE}/Contents/Resources/ViewRS.icns"

# Copy pre-generated dual-layer document format icons (48–1024px full name, 16–32px big letter)
if [ -d "assets/icons/macos" ]; then
  cp assets/icons/macos/doc-*.icns "${APP_BUNDLE}/Contents/Resources/"
fi

cat > "${APP_BUNDLE}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>ViewRS</string>
  <key>CFBundleDisplayName</key>
  <string>ViewRS</string>
  <key>CFBundleIdentifier</key>
  <string>io.github.pandajs404.viewrs</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleExecutable</key>
  <string>viewrs</string>
  <key>CFBundleIconFile</key>
  <string>ViewRS</string>
  <key>LSMinimumSystemVersion</key>
  <string>12.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key>
      <string>JPEG Image</string>
      <key>CFBundleTypeRole</key>
      <string>Viewer</string>
      <key>CFBundleTypeIconFile</key>
      <string>doc-jpg</string>
      <key>LSHandlerRank</key>
      <string>Alternate</string>
      <key>LSItemContentTypes</key>
      <array><string>public.jpeg</string></array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key>
      <string>PNG Image</string>
      <key>CFBundleTypeRole</key>
      <string>Viewer</string>
      <key>CFBundleTypeIconFile</key>
      <string>doc-png</string>
      <key>LSHandlerRank</key>
      <string>Alternate</string>
      <key>LSItemContentTypes</key>
      <array><string>public.png</string></array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key>
      <string>WebP Image</string>
      <key>CFBundleTypeRole</key>
      <string>Viewer</string>
      <key>CFBundleTypeIconFile</key>
      <string>doc-webp</string>
      <key>LSHandlerRank</key>
      <string>Alternate</string>
      <key>LSItemContentTypes</key>
      <array><string>org.webmproject.webp</string></array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key>
      <string>GIF Image</string>
      <key>CFBundleTypeRole</key>
      <string>Viewer</string>
      <key>CFBundleTypeIconFile</key>
      <string>doc-gif</string>
      <key>LSHandlerRank</key>
      <string>Alternate</string>
      <key>LSItemContentTypes</key>
      <array><string>com.compuserve.gif</string></array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key>
      <string>SVG Image</string>
      <key>CFBundleTypeRole</key>
      <string>Viewer</string>
      <key>CFBundleTypeIconFile</key>
      <string>doc-svg</string>
      <key>LSHandlerRank</key>
      <string>Alternate</string>
      <key>LSItemContentTypes</key>
      <array><string>public.svg-image</string></array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key>
      <string>JPEG XL Image</string>
      <key>CFBundleTypeRole</key>
      <string>Viewer</string>
      <key>CFBundleTypeIconFile</key>
      <string>doc-jxl</string>
      <key>LSHandlerRank</key>
      <string>Alternate</string>
      <key>LSItemContentTypes</key>
      <array><string>public.jpeg-xl</string></array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key>
      <string>AVIF Image</string>
      <key>CFBundleTypeRole</key>
      <string>Viewer</string>
      <key>CFBundleTypeIconFile</key>
      <string>doc-avif</string>
      <key>LSHandlerRank</key>
      <string>Alternate</string>
      <key>LSItemContentTypes</key>
      <array><string>public.avif</string></array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key>
      <string>TIFF Image</string>
      <key>CFBundleTypeRole</key>
      <string>Viewer</string>
      <key>CFBundleTypeIconFile</key>
      <string>doc-tiff</string>
      <key>LSHandlerRank</key>
      <string>Alternate</string>
      <key>LSItemContentTypes</key>
      <array><string>public.tiff</string></array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key>
      <string>Image</string>
      <key>CFBundleTypeRole</key>
      <string>Viewer</string>
      <key>LSHandlerRank</key>
      <string>Alternate</string>
      <key>LSItemContentTypes</key>
      <array><string>public.image</string></array>
    </dict>
  </array>
</dict>
</plist>
EOF

# Ad-hoc codesign so Apple Silicon macOS launches cleanly without invalid signature errors
codesign --force --deep --sign - "${APP_BUNDLE}"

cp -R "${APP_BUNDLE}" "${STAGE_DIR}/"
ln -s /Applications "${STAGE_DIR}/Applications"

hdiutil create -volname "ViewRS ${TAG}" -srcfolder "${STAGE_DIR}" -ov -format UDZO "${DMG_PATH}"

(cd "${OUT_DIR}" && shasum -a 256 "${DMG_NAME}" > "${DMG_NAME}.sha256")
rm -rf "${ICONSET_DIR}" "${STAGE_DIR}"
echo "Created ${DMG_PATH}"
