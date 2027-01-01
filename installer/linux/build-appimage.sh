#!/usr/bin/env bash
set -euo pipefail

VERSION=${VERSION:-1.0.0}
BIN=target/release/lan-mapper

if [ ! -f "$BIN" ]; then
    cargo build --release
fi

APPDIR=build/appimage
rm -rf "$APPDIR"

mkdir -p "$APPDIR/usr/bin"

cp "$BIN" "$APPDIR/usr/bin/lan-mapper"
cp installer/linux/lan-mapper.desktop "$APPDIR/lan-mapper.desktop"

chmod +x "$APPDIR/usr/bin/lan-mapper"
chmod +x "$APPDIR/lan-mapper.desktop"

linuxdeploy --appdir "$APPDIR" --output appimage

if ls LAN-Mapper*.appimage >/dev/null 2>&1; then
    mv LAN-Mapper*.appimage "LAN-Mapper-${VERSION}.appimage"
fi
