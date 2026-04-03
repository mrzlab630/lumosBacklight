#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

PACKAGE_NAME="lumosbacklight"
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
ARCH="$(dpkg --print-architecture)"
BUILD_DIR="$ROOT_DIR/.build/deb/${PACKAGE_NAME}_${VERSION}_${ARCH}"
DIST_DIR="$ROOT_DIR/dist"
PKG_ROOT="$BUILD_DIR/pkg"

rm -rf "$BUILD_DIR"
mkdir -p "$PKG_ROOT/DEBIAN"
mkdir -p "$PKG_ROOT/usr/bin"
mkdir -p "$PKG_ROOT/usr/share/applications"
mkdir -p "$PKG_ROOT/usr/share/icons/hicolor/scalable/apps"
mkdir -p "$PKG_ROOT/usr/share/doc/$PACKAGE_NAME"

cargo build --release

install -m 0755 "target/release/$PACKAGE_NAME" "$PKG_ROOT/usr/bin/$PACKAGE_NAME"
install -m 0644 "packaging/$PACKAGE_NAME.desktop" "$PKG_ROOT/usr/share/applications/$PACKAGE_NAME.desktop"
install -m 0644 "packaging/$PACKAGE_NAME.svg" "$PKG_ROOT/usr/share/icons/hicolor/scalable/apps/$PACKAGE_NAME.svg"
install -m 0644 "README.md" "$PKG_ROOT/usr/share/doc/$PACKAGE_NAME/README.md"

cat > "$PKG_ROOT/DEBIAN/control" <<EOF
Package: $PACKAGE_NAME
Version: $VERSION
Section: utils
Priority: optional
Architecture: $ARCH
Maintainer: mrz
Depends: libc6, libgcc-s1, libstdc++6, libglib2.0-0, libgtk-4-1, libadwaita-1-0, libgdk-pixbuf-2.0-0, libdbus-1-3
Description: Native Ubuntu desktop controller for Arduino Nano screen backlight
 A GTK4/libadwaita desktop app for controlling a WS2812/NeoPixel backlight
 connected to an Arduino Nano over serial. Includes color wheel selection,
 brightness, animation modes, scheduling and tray integration.
EOF

mkdir -p "$DIST_DIR"
dpkg-deb --build --root-owner-group "$PKG_ROOT" "$DIST_DIR/${PACKAGE_NAME}_${VERSION}_${ARCH}.deb"

echo "$DIST_DIR/${PACKAGE_NAME}_${VERSION}_${ARCH}.deb"
