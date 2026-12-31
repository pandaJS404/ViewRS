#!/usr/bin/env bash
set -euo pipefail

# Build a clean Debian/Ubuntu .deb package for ViewRS.
# Usage: packaging/linux/package-deb.sh <tag> <arch> <binary_path> <output_dir>
# Example: packaging/linux/package-deb.sh v0.2.14 amd64 target/release/viewrs dist

TAG="${1:?tag required (e.g. v0.2.14)}"
DEB_ARCH="${2:?deb arch required (e.g. amd64)}"
BIN="${3:?binary path required}"
OUT_DIR="${4:?output dir required}"

VERSION="${TAG#v}"
PKG_DIR="${OUT_DIR}/deb-pkg"
DEB_NAME="ViewRS-${TAG}-linux-x64.deb"
DEB_PATH="${OUT_DIR}/${DEB_NAME}"

rm -rf "${PKG_DIR}" "${DEB_PATH}"
mkdir -p \
  "${PKG_DIR}/DEBIAN" \
  "${PKG_DIR}/usr/bin" \
  "${PKG_DIR}/usr/share/applications" \
  "${PKG_DIR}/usr/share/icons/hicolor/512x512/apps" \
  "${PKG_DIR}/usr/share/doc/viewrs"

cp "${BIN}" "${PKG_DIR}/usr/bin/viewrs"
chmod 755 "${PKG_DIR}/usr/bin/viewrs"

cp "assets/icon.png" "${PKG_DIR}/usr/share/icons/hicolor/512x512/apps/viewrs.png"
cp LICENSE THIRD_PARTY_NOTICES.md CHANGELOG.md README.md README.en.md README.zh-TW.md README.ja.md "${PKG_DIR}/usr/share/doc/viewrs/"

cat > "${PKG_DIR}/usr/share/applications/viewrs.desktop" <<EOF
[Desktop Entry]
Name=ViewRS
Comment=Minimalist GPU-accelerated image viewer
Exec=/usr/bin/viewrs %f
Icon=viewrs
StartupWMClass=viewrs
Terminal=false
Type=Application
Categories=Graphics;Viewer;Photography;
MimeType=image/jpeg;image/png;image/webp;image/gif;image/bmp;image/tiff;image/x-icon;image/x-tga;image/x-portable-anymap;image/svg+xml;image/jxl;image/x-canon-cr2;image/x-canon-cr3;image/x-canon-crw;image/x-nikon-nef;image/x-nikon-nrw;image/x-sony-arw;image/x-adobe-dng;image/x-fuji-raf;image/x-olympus-orf;image/x-panasonic-rw2;image/x-pentax-pef;image/x-samsung-srw;image/x-sigma-x3f;image/x-minolta-mrw;image/x-epson-erf;image/x-kodak-kdc;image/x-kodak-dcr;image/x-phaseone-iiq;image/x-hasselblad-3fr;image/x-leica-rwl;image/x-gopro-gpr;image/x-panasonic-raw;
EOF

cat > "${PKG_DIR}/DEBIAN/control" <<EOF
Package: viewrs
Version: ${VERSION}
Section: graphics
Priority: optional
Architecture: ${DEB_ARCH}
Maintainer: ViewRS Contributors <https://github.com/pandaJS404/ViewRS/issues>
Homepage: https://github.com/pandaJS404/ViewRS
Depends: libc6, libfontconfig1, libfreetype6, libxkbcommon0, libxcb1, libwayland-client0
Recommends: libxkbcommon-x11-0, libxcb-render0, libxcb-shape0, libxcb-xfixes0, libvulkan1, libasound2t64 | libasound2, xdg-desktop-portal
Description: Minimalist, GPU-accelerated cross-platform image viewer
 Built with Rust and GPUI. Supports EXIF metadata, filmstrip preview,
 slideshow playback, native printing, and Windows Photos shortcuts.
EOF

dpkg-deb --build "${PKG_DIR}" "${DEB_PATH}"
(cd "${OUT_DIR}" && sha256sum "${DEB_NAME}" > "${DEB_NAME}.sha256")
rm -rf "${PKG_DIR}"
echo "Created ${DEB_PATH}"
